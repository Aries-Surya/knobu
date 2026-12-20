"""Tests for AWS CLI profile create, view, edit, rename, and delete helpers."""

from __future__ import annotations

import os
from pathlib import Path
import stat

from knobu.modules.powertools.aws_cli import (
    delete_aws_profile,
    get_aws_profile_details,
    load_aws_profiles,
    save_aws_profile,
    validate_aws_profile_name,
)


def test_validate_aws_profile_name() -> None:
    assert validate_aws_profile_name("") is not None
    assert validate_aws_profile_name("bad name") is not None
    assert validate_aws_profile_name("bad[name]") is not None
    assert validate_aws_profile_name("sso-session corp") is not None
    assert validate_aws_profile_name("prod-us_east.1") is None
    assert validate_aws_profile_name("default") is None


def test_create_view_update_rename_delete_profile(tmp_path: Path) -> None:
    aws_dir = tmp_path / ".aws"

    # Create
    ok, msg = save_aws_profile(
        "dev",
        region="us-east-1",
        output="json",
        access_key_id="AKIAIOSFODNN7EXAMPLE",
        secret_access_key="wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY",
        aws_dir=aws_dir,
    )
    assert ok, msg
    assert stat.S_IMODE(os.stat(aws_dir / "config").st_mode) == 0o600
    assert stat.S_IMODE(os.stat(aws_dir / "credentials").st_mode) == 0o600

    profiles = load_aws_profiles(aws_dir)
    assert [p.name for p in profiles] == ["dev"]
    assert profiles[0].region == "us-east-1"
    assert profiles[0].output == "json"
    assert profiles[0].has_keys is True

    # Duplicate create rejected
    ok, _ = save_aws_profile("dev", region="eu-west-1", aws_dir=aws_dir)
    assert not ok

    # View details (never exposes raw secret)
    details = get_aws_profile_details("dev", aws_dir)
    assert details is not None
    assert details["region"] == "us-east-1"
    assert details["access_key_id_masked"] == "AKIA****MPLE"
    assert "aws_secret_access_key" not in details

    # Update region without overwriting existing credentials
    ok, msg = save_aws_profile(
        "dev",
        region="ap-south-1",
        output="yaml",
        original_name="dev",
        aws_dir=aws_dir,
    )
    assert ok, msg
    details = get_aws_profile_details("dev", aws_dir)
    assert details is not None
    assert details["region"] == "ap-south-1"
    assert details["output"] == "yaml"
    assert details["has_keys"] is True
    assert details["access_key_id_masked"] == "AKIA****MPLE"

    # Rename preserves credentials
    ok, msg = save_aws_profile(
        "dev-india",
        region="ap-south-1",
        output="yaml",
        original_name="dev",
        aws_dir=aws_dir,
    )
    assert ok, msg
    assert [p.name for p in load_aws_profiles(aws_dir)] == ["dev-india"]
    details = get_aws_profile_details("dev-india", aws_dir)
    assert details is not None
    assert details["has_keys"] is True

    # Delete
    ok, msg = delete_aws_profile("dev-india", aws_dir)
    assert ok, msg
    assert load_aws_profiles(aws_dir) == []
    assert get_aws_profile_details("dev-india", aws_dir) is None

    # Deleting non-existent profile fails gracefully
    ok, _ = delete_aws_profile("missing", aws_dir)
    assert not ok


def test_sso_and_role_profile_roundtrip(tmp_path: Path) -> None:
    aws_dir = tmp_path / ".aws"
    ok, msg = save_aws_profile(
        "corp-sso",
        region="eu-central-1",
        role_arn="arn:aws:iam::123456789012:role/Admin",
        source_profile="base",
        sso_start_url="https://example.awsapps.com/start",
        sso_region="eu-central-1",
        sso_account_id="123456789012",
        sso_role_name="PowerUser",
        aws_dir=aws_dir,
    )
    assert ok, msg
    details = get_aws_profile_details("corp-sso", aws_dir)
    assert details is not None
    assert details["sso_start_url"] == "https://example.awsapps.com/start"
    assert details["sso_account_id"] == "123456789012"
    assert details["role_arn"] == "arn:aws:iam::123456789012:role/Admin"
    assert details["has_keys"] is False
