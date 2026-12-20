"""Tests for OS-critical / firmware package filtering and uninstall protection."""

from __future__ import annotations

from knobu.modules.powertools.cleaner import is_protected_package, uninstall_package


def test_protected_apt_packages() -> None:
    assert is_protected_package("linux-image-6.8.0-generic", "apt")
    assert is_protected_package("fwupd", "apt")
    assert is_protected_package("ubuntu-desktop", "apt")
    assert is_protected_package("systemd", "apt")
    assert is_protected_package("sudo", "apt")
    assert is_protected_package("some-lib", "apt", essential="yes")
    assert is_protected_package("some-pkg", "apt", priority="required")
    assert is_protected_package("some-pkg", "apt", priority="important")
    assert not is_protected_package("vlc", "apt", essential="no", priority="optional")
    assert not is_protected_package("htop", "apt")


def test_protected_snap_packages() -> None:
    assert is_protected_package("core22", "snap")
    assert is_protected_package("snapd", "snap")
    assert is_protected_package("firmware-updater", "snap")
    assert is_protected_package("gnome-42-2204", "snap")
    assert is_protected_package("gtk-common-themes", "snap")
    assert not is_protected_package("code", "snap")


def test_uninstall_refuses_protected_package() -> None:
    ok, msg = uninstall_package("systemd", "apt")
    assert not ok
    assert "protected" in msg.lower()

    ok, msg = uninstall_package("firmware-updater", "snap")
    assert not ok
    assert "protected" in msg.lower()
