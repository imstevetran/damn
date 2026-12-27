# Plays a serial device for tests/serial/serial.ely: a pseudo-terminal's
# other end, which waits for the program's hello, then sends a CRSF frame.
import os, pty, subprocess, sys, termios, tty, time

master, slave = pty.openpty()
tty.setraw(master)
path = os.ttyname(slave)
frame = [int(b) for b in sys.argv[2].split(",")]
program = subprocess.Popen(sys.argv[1].split("\x1f") + ["--", path, sys.argv[3]], stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
got = b""
deadline = time.time() + 240
while b"\n" not in got and time.time() < deadline:
    import select
    r, _, _ = select.select([master], [], [], 0.5)
    if r:
        got += os.read(master, 100)
print("device got " + repr(got))
os.write(master, bytes(frame[:10]))
time.sleep(0.05)
os.write(master, bytes(frame[10:]))
out, _ = program.communicate(timeout=240)
print(out.decode())
