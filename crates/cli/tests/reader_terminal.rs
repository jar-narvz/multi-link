#![cfg(unix)]
use std::process::Command;

#[test]
fn background_watch_on_terminal_is_not_stopped_by_sigttin() {
    let root = tempfile::tempdir().unwrap();
    let output = Command::new("python3")
        .arg("-c")
        .arg(
            r#"
import errno, os, pty, select, signal, sys, time
pid, master = pty.fork()
if pid == 0:
    for sig in [signal.SIGTTIN, signal.SIGTTOU, signal.SIGTSTP]: signal.signal(sig,signal.SIG_DFL)
    os.execl('/bin/sh', 'sh', '-mc', '''
"$1" menubar --json --watch --root "$2" --now 2026-12-28T20:00:30Z >/dev/null 2>&1 &
watch_pid=$!
sleep 0.5
jobs -l
kill "$watch_pid" 2>/dev/null
kill -CONT "$watch_pid" 2>/dev/null
wait "$watch_pid" 2>/dev/null
exit 0
''', 'sh', sys.argv[1], sys.argv[2])
data = bytearray()
try:
    deadline = time.monotonic() + 10
    while time.monotonic() < deadline:
        ready, _, _ = select.select([master], [], [], .1)
        if ready:
            try:
                chunk = os.read(master, 4096)
                if not chunk: break
                data.extend(chunk)
            except OSError as e:
                if e.errno == errno.EIO: break
                raise
        if os.waitpid(pid, os.WNOHANG)[0]: break
    else:
        os.kill(pid, 9)
        raise RuntimeError('job-control shell timed out')
finally:
    os.close(master)
print(data.decode(errors='replace'))
assert b'Running' in data, data
assert b'Stopped' not in data, data
"#,
        )
        .arg(env!("CARGO_BIN_EXE_multi-link"))
        .arg(root.path())
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn terminal_watch_does_not_consume_visibility_protocol() {
    let root = tempfile::tempdir().unwrap();
    let output = Command::new("python3").arg("-c").arg(r#"
import errno, os, pty, select, signal, sys, time
pid, master = pty.fork()
if pid == 0:
    os.execl(sys.argv[1],sys.argv[1],'menubar','--json','--watch','--root',sys.argv[2],'--now','2026-12-28T20:00:30Z')
def read_for(seconds, until_report=False):
    data = bytearray(); deadline = time.monotonic()+seconds
    while time.monotonic() < deadline:
        if select.select([master],[],[],.02)[0]:
            try: data.extend(os.read(master,65536))
            except OSError as e:
                if e.errno == errno.EIO: break
                raise
            if until_report and b'"repos"' in data: break
    return data
try:
    first = read_for(5,True); assert b'"repos"' in first, first
    os.write(master,b'popover open\n')
    data = read_for(.5)
    assert b'"tick"' not in data, data
finally:
    os.kill(pid,signal.SIGTERM); os.waitpid(pid,0); os.close(master)
"#).arg(env!("CARGO_BIN_EXE_multi-link")).arg(root.path()).output().unwrap();
    assert!(
        output.status.success(),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}
