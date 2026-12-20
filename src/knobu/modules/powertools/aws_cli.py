"""AWS CLI configuration reader & active profile switcher."""

from __future__ import annotations

import configparser
from dataclasses import dataclass
import os
from pathlib import Path
import re
import shutil
import subprocess

from knobu.modules.powertools.envvars import EnvEntry, load_profiles, save_profiles

AWS_DIR = Path.home() / ".aws"
_PROFILE_NAME_RE = re.compile(r"^[A-Za-z0-9._:@/-]+$")


def _config_section_name(name: str) -> str:
    return "default" if name == "default" else f"profile {name}"


def _read_ini(path: Path) -> configparser.ConfigParser:
    parser = configparser.ConfigParser()
    if path.is_file():
        parser.read_string(path.read_text(encoding="utf-8", errors="ignore"))
    return parser


def _write_ini(path: Path, parser: configparser.ConfigParser) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    try:
        os.chmod(path.parent, 0o700)
    except OSError:
        pass
    from io import StringIO
    buf = StringIO()
    parser.write(buf)
    path.write_text(buf.getvalue(), encoding="utf-8")
    try:
        os.chmod(path, 0o600)
    except OSError:
        pass


def _mask_key(val: str) -> str:
    val = val.strip()
    if not val:
        return ""
    if len(val) <= 8:
        return "*" * len(val)
    return f"{val[:4]}****{val[-4:]}"


def validate_aws_profile_name(name: str) -> str | None:
    cleaned = name.strip()
    if not cleaned:
        return "Profile name is required."
    if cleaned.startswith("sso-session "):
        return "Profile name cannot start with 'sso-session '."
    if not _PROFILE_NAME_RE.match(cleaned):
        return "Profile name may only contain letters, numbers, and . _ : @ / -"
    return None


@dataclass(frozen=True)
class AwsProfile:
    name: str
    region: str = ""
    output: str = ""
    has_sso: bool = False
    role_arn: str = ""
    has_keys: bool = False


def parse_aws_files(config_text: str, creds_text: str) -> list[AwsProfile]:
    """Parse ~/.aws/config and ~/.aws/credentials without ever exposing secret values."""
    cfg = configparser.ConfigParser()
    cfg.read_string(config_text)
    creds = configparser.ConfigParser()
    creds.read_string(creds_text)

    names: list[str] = []
    seen: set[str] = set()

    for sec in cfg.sections():
        name = sec[8:].strip() if sec.startswith("profile ") else sec.strip()
        if name and name not in seen and not sec.startswith("sso-session "):
            seen.add(name)
            names.append(name)

    for sec in creds.sections():
        name = sec.strip()
        if name and name not in seen:
            seen.add(name)
            names.append(name)

    profiles: list[AwsProfile] = []
    for name in names:
        cfg_sec = "default" if name == "default" else f"profile {name}"
        sec_data = cfg[cfg_sec] if cfg_sec in cfg else (cfg[name] if name in cfg else {})
        cred_data = creds[name] if name in creds else {}
        profiles.append(AwsProfile(
            name=name,
            region=str(sec_data.get("region", "")),
            output=str(sec_data.get("output", "")),
            has_sso=bool(sec_data.get("sso_start_url") or sec_data.get("sso_session")),
            role_arn=str(sec_data.get("role_arn", "")),
            has_keys=bool(cred_data.get("aws_access_key_id")),
        ))
    return profiles


def load_aws_profiles(aws_dir: Path = AWS_DIR) -> list[AwsProfile]:
    cfg_p = aws_dir / "config"
    cred_p = aws_dir / "credentials"
    cfg_txt = cfg_p.read_text(encoding="utf-8", errors="ignore") if cfg_p.is_file() else ""
    cred_txt = cred_p.read_text(encoding="utf-8", errors="ignore") if cred_p.is_file() else ""
    return parse_aws_files(cfg_txt, cred_txt)


def get_active_aws_profile() -> str:
    """Return the active AWS CLI profile from systemd user env, environment.d, or process env."""
    if shutil.which("systemctl"):
        try:
            r = subprocess.run(["systemctl", "--user", "show-environment"],
                               capture_output=True, text=True, timeout=2, check=False)
            if r.returncode == 0:
                env_map = {}
                for ln in r.stdout.splitlines():
                    if "=" in ln:
                        k, v = ln.split("=", 1)
                        env_map[k] = v
                if env_map.get("AWS_PROFILE"):
                    return env_map["AWS_PROFILE"]
                if env_map.get("AWS_DEFAULT_PROFILE"):
                    return env_map["AWS_DEFAULT_PROFILE"]
        except (OSError, subprocess.TimeoutExpired):
            pass

    active_prof, profs = load_profiles()
    for item in profs.get(active_prof, []):
        if item.enabled and item.key in ("AWS_PROFILE", "AWS_DEFAULT_PROFILE") and item.value:
            return item.value

    return os.environ.get("AWS_PROFILE") or os.environ.get("AWS_DEFAULT_PROFILE") or "default"


def set_active_aws_profile(profile: str, region: str = "") -> tuple[bool, str]:
    """Set active AWS_PROFILE (and optional region) via environment.d and live user session."""
    active_name, profs = load_profiles()
    entries = profs.setdefault(active_name, [])

    def upsert(key: str, val: str, enable: bool = True) -> None:
        for item in entries:
            if item.key == key:
                item.value = val
                item.enabled = enable
                return
        entries.append(EnvEntry(key=key, value=val, enabled=enable))

    upsert("AWS_PROFILE", profile, True)
    if region:
        upsert("AWS_DEFAULT_REGION", region, True)
    return save_profiles(active_name, profs, apply_live=True)


_CONFIG_FIELDS = (
    "region",
    "output",
    "role_arn",
    "source_profile",
    "sso_start_url",
    "sso_region",
    "sso_account_id",
    "sso_role_name",
)


def get_aws_profile_details(name: str, aws_dir: Path = AWS_DIR) -> dict[str, object] | None:
    """Return non-secret configuration details for a single AWS profile."""
    cfg = _read_ini(aws_dir / "config")
    creds = _read_ini(aws_dir / "credentials")

    cfg_sec = _config_section_name(name)
    sec_data = cfg[cfg_sec] if cfg_sec in cfg else (cfg[name] if name in cfg else None)
    cred_data = creds[name] if name in creds else None
    if sec_data is None and cred_data is None:
        return None

    details: dict[str, object] = {"name": name}
    for key in _CONFIG_FIELDS:
        details[key] = str(sec_data.get(key, "")) if sec_data is not None else ""
    ak = str(cred_data.get("aws_access_key_id", "")) if cred_data is not None else ""
    details["has_keys"] = bool(ak)
    details["access_key_id_masked"] = _mask_key(ak)
    details["has_session_token"] = bool(cred_data.get("aws_session_token")) if cred_data is not None else False
    return details


def save_aws_profile(
    name: str,
    *,
    region: str = "",
    output: str = "",
    access_key_id: str = "",
    secret_access_key: str = "",
    session_token: str = "",
    role_arn: str = "",
    source_profile: str = "",
    sso_start_url: str = "",
    sso_region: str = "",
    sso_account_id: str = "",
    sso_role_name: str = "",
    original_name: str = "",
    aws_dir: Path = AWS_DIR,
) -> tuple[bool, str]:
    """Create or update an AWS CLI profile in ~/.aws/config and ~/.aws/credentials."""
    name = name.strip()
    original_name = original_name.strip()
    err = validate_aws_profile_name(name)
    if err:
        return False, err

    cfg_path = aws_dir / "config"
    cred_path = aws_dir / "credentials"
    cfg = _read_ini(cfg_path)
    creds = _read_ini(cred_path)

    new_cfg_sec = _config_section_name(name)
    if not original_name and (new_cfg_sec in cfg or name in cfg or name in creds):
        return False, f"Profile '{name}' already exists."

    old_cfg_sec = _config_section_name(original_name) if original_name else ""
    old_creds_items: dict[str, str] = {}
    if original_name and original_name in creds:
        old_creds_items = dict(creds[original_name].items())

    # Rename cleanup if needed
    if original_name and original_name != name:
        for sec in (old_cfg_sec, original_name):
            if sec and cfg.has_section(sec):
                cfg.remove_section(sec)
        if creds.has_section(original_name):
            creds.remove_section(original_name)

    # Update config section
    if not cfg.has_section(new_cfg_sec):
        cfg.add_section(new_cfg_sec)
    if name != "default" and cfg.has_section(name):
        cfg.remove_section(name)

    values = {
        "region": region.strip(),
        "output": output.strip(),
        "role_arn": role_arn.strip(),
        "source_profile": source_profile.strip(),
        "sso_start_url": sso_start_url.strip(),
        "sso_region": sso_region.strip(),
        "sso_account_id": sso_account_id.strip(),
        "sso_role_name": sso_role_name.strip(),
    }
    for key, val in values.items():
        if val:
            cfg.set(new_cfg_sec, key, val)
        elif cfg.has_option(new_cfg_sec, key):
            cfg.remove_option(new_cfg_sec, key)

    if not cfg.options(new_cfg_sec):
        cfg.remove_section(new_cfg_sec)

    # Update credentials section
    ak = access_key_id.strip()
    sk = secret_access_key.strip()
    st = session_token.strip()
    creds_changed = False

    if ak or sk or st:
        if not creds.has_section(name):
            creds.add_section(name)
        if ak:
            creds.set(name, "aws_access_key_id", ak)
        if sk:
            creds.set(name, "aws_secret_access_key", sk)
        if st:
            creds.set(name, "aws_session_token", st)
        elif (ak or sk) and creds.has_option(name, "aws_session_token"):
            creds.remove_option(name, "aws_session_token")
        creds_changed = True
    elif original_name and original_name != name and old_creds_items:
        if not creds.has_section(name):
            creds.add_section(name)
        for k, v in old_creds_items.items():
            creds.set(name, k, v)
        creds_changed = True

    try:
        _write_ini(cfg_path, cfg)
        if creds_changed or (original_name and original_name != name and old_creds_items):
            _write_ini(cred_path, creds)
    except OSError as exc:
        return False, f"Failed to write AWS files: {exc}"

    verb = "Updated" if original_name else "Created"
    return True, f"{verb} AWS profile '{name}'."


def delete_aws_profile(name: str, aws_dir: Path = AWS_DIR) -> tuple[bool, str]:
    """Delete an AWS CLI profile from ~/.aws/config and ~/.aws/credentials."""
    name = name.strip()
    if not name:
        return False, "Profile name is required."

    cfg_path = aws_dir / "config"
    cred_path = aws_dir / "credentials"
    cfg = _read_ini(cfg_path)
    creds = _read_ini(cred_path)

    removed_cfg = False
    for sec in (_config_section_name(name), name):
        if cfg.has_section(sec):
            cfg.remove_section(sec)
            removed_cfg = True

    removed_creds = False
    if creds.has_section(name):
        creds.remove_section(name)
        removed_creds = True

    if not removed_cfg and not removed_creds:
        return False, f"Profile '{name}' not found."

    try:
        if removed_cfg:
            _write_ini(cfg_path, cfg)
        if removed_creds:
            _write_ini(cred_path, creds)
    except OSError as exc:
        return False, f"Failed to update AWS files: {exc}"

    return True, f"Deleted AWS profile '{name}'."
