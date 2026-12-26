"""Install one verified macOS build without replacing a synced bundle directory."""

import ctypes
import fcntl
import os
import re
import subprocess
import sys
import tempfile
from contextlib import ExitStack, contextmanager
from pathlib import Path
from zipfile import BadZipFile, ZipFile


# Darwin <sys/stdio.h>. Both paths must be on the same volume.
RENAME_SWAP = 0x2
RENAME_EXCL = 0x4


def rename(source, destination, flags):
    renamex = ctypes.CDLL(None, use_errno=True).renamex_np
    renamex.argtypes = (ctypes.c_char_p, ctypes.c_char_p, ctypes.c_uint)
    if renamex(os.fsencode(source), os.fsencode(destination), flags):
        error = ctypes.get_errno()
        raise OSError(error, os.strerror(error), str(destination))


@contextmanager
def install(source, destination):
    """Keep the previous item in staging until both outputs pass verification."""
    exists = destination.exists()
    if destination.is_symlink() or (exists and source.is_dir() != destination.is_dir()):
        raise ValueError(f"Unexpected destination: {destination}")
    rename(source, destination, RENAME_SWAP if exists else RENAME_EXCL)
    try:
        yield
    except BaseException:
        if exists:
            rename(source, destination, RENAME_SWAP)
        else:
            rename(destination, source, RENAME_EXCL)
        raise


def same_archive(staged, current):
    # ditto stamps each new ZIP with build times. Compare payload and permissions.
    if current.is_symlink() or not current.is_file():
        return False
    try:
        with ZipFile(staged) as new, ZipFile(current) as old:
            if sorted(new.namelist()) != sorted(old.namelist()):
                return False
            for item in new.infolist():
                other = old.getinfo(item.filename)
                if (item.external_attr != other.external_attr
                        or item.file_size != other.file_size
                        or new.read(item) != old.read(other)):
                    return False
            return True
    except BadZipFile:
        return False


def same_contents(source, destination):
    if destination.is_symlink() or not destination.is_dir():
        return False
    return subprocess.run(["diff", "-qr", source, destination],
                          stdout=subprocess.DEVNULL, check=False).returncode == 0


def check_not_running(binary, app):
    # Removing a live executable can break AppKit's identity check when it
    # starts the file dialog service. Match this file, including MCP processes.
    if not binary.exists():
        return
    result = subprocess.run(
        ["/usr/sbin/lsof", "-nP", "-a", "-d", "txt", "-Fp", "--", binary],
        capture_output=True, text=True,
    )
    if result.returncode == 0:
        raise RuntimeError(
            f"{app} is in use. Save your work, quit this copy and stop any MCP "
            "servers running from it, then build again."
        )
    # lsof returns 1 with no diagnostics when there are no matching files.
    if result.returncode != 1 or result.stderr or result.stdout:
        raise RuntimeError(f"Could not check whether {app} is running. {result.stderr.strip()}")


def verify(app, extracted):
    if not same_contents(extracted, app):
        raise ValueError(f"Installed contents differ from the verified ZIP: {app}")
    # File Provider can attach FinderInfo to the outer directory at any time.
    # Leave it alone. The staged app and the extracted ZIP passed strict checks.
    args = ["codesign", "--verify"]
    if b"com.apple.FinderInfo" not in subprocess.check_output(["xattr", app]).splitlines():
        args.append("--strict")
    subprocess.run([*args, app], check=True)


def preserve_copies(dist, name, target):
    pattern = re.compile(re.escape(name) + r"(?: ?[0-9]+| \([0-9]+\))\.(?:app|zip)")
    previous = None
    for item in dist.iterdir():
        if pattern.fullmatch(item.name):
            if previous is None:
                previous = Path(tempfile.mkdtemp(prefix="previous.", dir=target))
            saved = previous / (item.name + ".previous")
            rename(item, saved, RENAME_EXCL)
            print(f"Moved {item.name} out of dist to {saved}")


def publish(staging, dist, name, executable):
    source = staging / (name + ".app")
    archive = staging / (name + ".zip")
    app = dist / source.name
    zip_path = dist / archive.name
    extracted = staging / "verify" / source.name
    if app.is_symlink() or (app.exists() and not app.is_dir()):
        raise ValueError(f"Unexpected app path: {app}")

    # Keep the .app directory and its File Provider identity across updates.
    # Swap the complete signed payload at once, including any removed resources.
    with ExitStack() as transaction:
        if not app.exists():
            transaction.enter_context(install(source, app))
        elif (not os.access(app / "Contents/MacOS" / executable, os.X_OK)
              or not same_contents(source, app)):
            check_not_running(app / "Contents/MacOS" / executable, app)
            transaction.enter_context(install(source / "Contents", app / "Contents"))
            # A launch during the first check must also roll back the swap.
            check_not_running(source / "Contents/MacOS" / executable, app)
        if not same_archive(archive, zip_path):
            transaction.enter_context(install(archive, zip_path))
        verify(app, extracted)


if __name__ == "__main__":
    staging, dist = map(Path, sys.argv[1:3])
    name, executable = sys.argv[3:]
    # Serialize the short install step, including independent build entry points.
    fd = os.open(dist, os.O_RDONLY)
    try:
        fcntl.flock(fd, fcntl.LOCK_EX)
        try:
            publish(staging, dist, name, executable)
        except RuntimeError as error:
            raise SystemExit(str(error)) from error
        preserve_copies(dist, name, Path("target"))
    finally:
        os.close(fd)
