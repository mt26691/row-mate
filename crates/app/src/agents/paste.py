"""Pastes a text into a shell on a terminal of its own, and prints what each `claude` in it was called with.

    python3 -I paste.py sh|bash|zsh marked|typed TEXT

`claude` is a function that reads its input to the end of what is there, as the real one does. A terminal marks the two
ends of what is pasted if the shell has asked for that. `typed` is a terminal that does not know how, so it sends the text
as if somebody had typed it.
"""

import os
import pty
import select
import shlex
import signal
import sys
import tempfile
import time

PROMPT = b"READY> "
WANTS_MARKS = b"\x1b[?2004h"
CLAUDE = (
    'claude() { (IFS="|"; printf "%s\\n" "$*") >> "$HEARD"; '
    'python3 -I -c "import os, select\nwhile select.select([0], [], [], .3)[0]: os.read(0, 4096)"; }'
)
ARGUMENTS = {"sh": ["-i"], "bash": ["--norc", "--noprofile", "-i"], "zsh": ["-f", "-i"]}


class Terminal:
    def __init__(self, number):
        self.number = number
        self.seen = b""
        self.all = b""

    def write(self, words):
        os.write(self.number, words)

    def shows(self, words, seconds):
        """Whether this comes within the time. What stood before it is forgotten then."""
        end = time.monotonic() + seconds
        while words not in self.seen:
            left = end - time.monotonic()
            if left <= 0 or not select.select([self.number], [], [], left)[0]:
                return False
            new = os.read(self.number, 4096)
            self.seen += new
            self.all += new
        self.seen = self.seen.split(words, 1)[1]
        return True

    def wait_for(self, words):
        if not self.shows(words, 20):
            sys.exit(f"the shell does not show {words!r} but {self.seen[-400:]!r}")


def main():
    shell, how, text = sys.argv[1:]
    with tempfile.TemporaryDirectory() as folder:
        heard = os.path.join(folder, "heard")
        start = os.path.join(folder, "start")
        with open(start, "w", encoding="utf-8") as file:
            file.write(CLAUDE + "\n")
        environment = {
            "HEARD": heard,
            "HOME": folder,
            "PATH": os.environ["PATH"],
            "PS1": PROMPT.decode(),
            "TERM": "xterm",
        }
        child, number = pty.fork()
        if child == 0:
            os.chdir(folder)
            os.execvpe(shell, [shell, *ARGUMENTS[shell]], environment)
        terminal = Terminal(number)
        terminal.wait_for(PROMPT)
        terminal.write(f". {shlex.quote(start)}; echo LOA''DED\r".encode())
        terminal.wait_for(b"LOADED\r\n")
        terminal.wait_for(PROMPT)
        # Some ask for the marks after the prompt.
        terminal.shows(WANTS_MARKS, 0.3)
        pasted = text.encode()
        if how == "marked" and WANTS_MARKS in terminal.all:
            pasted = b"\x1b[200~" + pasted + b"\x1b[201~"
        # Enter comes later, as from a person.
        terminal.write(pasted)
        time.sleep(0.5)
        terminal.write(b"\r")
        # A program that still reads takes the question, so it is asked again.
        for _ in range(20):
            terminal.write(b"echo DO''NE\r")
            if terminal.shows(b"DONE\r\n", 1):
                break
        else:
            sys.exit(f"the shell does not come back: {terminal.seen[-400:]!r}")
        os.kill(child, signal.SIGKILL)
        os.waitpid(child, 0)
        with open(heard, encoding="utf-8") as file:
            sys.stdout.write(file.read())


main()
