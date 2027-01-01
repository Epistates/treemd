"""Exercise a real terminal session without reading the user's configuration."""
import fcntl
import os
from pathlib import Path
import pty
import select
import signal
import struct
import sys
import tempfile
import termios
import time


def resize(fd, rows, cols):
    fcntl.ioctl(fd, termios.TIOCSWINSZ, struct.pack("HHHH", rows, cols, 0, 0))


def expect(fd, token):
    screen = bytearray()
    deadline = time.monotonic() + 12
    while token not in screen:
        if not select.select([fd], [], [], max(0, deadline - time.monotonic()))[0]:
            raise TimeoutError((token, screen[-300:]))
        chunk = os.read(fd, 65536)
        if not chunk:
            raise EOFError(token)
        screen.extend(chunk)


with tempfile.TemporaryDirectory() as directory:
    doc = Path(directory) / "fixture.md"
    doc.write_text("# Alpha\nFirst paragraph\n# Beta\nSecond paragraph\n\n"
                   "| Label | Value |\n|---|---|\n| Item | 42 |\n")
    pid, fd = pty.fork()
    if pid == 0:
        resize(0, 24, 90)
        os.execve(sys.argv[1], [sys.argv[1], "--no-images", "--color-mode", "none", str(doc)],
                  dict(HOME=directory, XDG_CONFIG_HOME=directory, TERM="xterm-256color",
                       LANG="en_US.UTF-8", PATH=os.defpath))
    try:
        expect(fd, b"Alpha")
        if sys.platform == "linux":
            # The watcher is active before the first frame. Editors often
            # replace the file on save. The next write must still be seen.
            replacement = doc.with_suffix(".tmp")
            replacement.write_text(doc.read_text().replace("paragraph", "paragraph revised", 1))
            replacement.replace(doc)
            expect(fd, b"revised")
            doc.write_text(doc.read_text().replace("revised", "REVISED"))
            expect(fd, b"REVISED")
        os.write(fd, b"j")
        expect(fd, b"Second")
        resize(fd, 18, 55)
        os.write(fd, b"?")
        expect(fd, b"Moving")
        os.write(fd, b"\x1b")
        # HELP and READ share the E, so a differential redraw only emits R
        # and AD. Exercise the reading keys instead of matching a full label.
        expect(fd, b"search")
        os.write(fd, b"\t")
        expect(fd, b"TABLE")
        os.write(fd, b"\r")
        expect(fd, b"Row 1")
        os.write(fd, b"\x1b")
        expect(fd, b"search")
        os.write(fd, b"q")
        expect(fd, b"\x1b[?1049l")
        deadline = time.monotonic() + 5
        while time.monotonic() < deadline:
            done, status = os.waitpid(pid, os.WNOHANG)
            if done:
                pid = None
                if status:
                    raise SystemExit(f"Terminal exited with status {status}")
                break
            # Keep reading, as a terminal does. Output written on the way out
            # otherwise fills the pseudo-terminal and the child never exits.
            if select.select([fd], [], [], .05)[0]:
                try:
                    os.read(fd, 65536)
                except OSError:
                    pass
        else:
            raise TimeoutError("Terminal did not exit")
    finally:
        # Close the terminal before reaping: a child with output still queued
        # for an unread terminal cannot finish exiting, and waitpid hangs.
        os.close(fd)
        if pid:
            os.kill(pid, signal.SIGKILL)
            os.waitpid(pid, 0)
