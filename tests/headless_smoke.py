"""Real headless Chrome smoke against synthetic local HTML; never visits Facebook."""
import argparse
import json
import os
from pathlib import Path
import socket
import subprocess
import tempfile
import time
from urllib.parse import quote
from urllib.request import Request, urlopen


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--driver", required=True)
    args = parser.parse_args()
    with socket.socket() as port_socket:
        port_socket.bind(("127.0.0.1", 0))
        port = port_socket.getsockname()[1]
    process = subprocess.Popen(
        [args.driver, f"--port={port}", "--allowed-ips=127.0.0.1", "--log-level=SEVERE"],
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
        creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0),
    )
    base = f"http://127.0.0.1:{port}"
    session = None
    try:
        for _ in range(40):
            try:
                request(base + "/status")
                break
            except OSError:
                if process.poll() is not None:
                    raise RuntimeError("Synthetic ChromeDriver exited before readiness") from None
                time.sleep(0.25)
        with tempfile.TemporaryDirectory(prefix="messenger-headless-test-") as profile:
            chrome_options = {
                "args": ["--headless=new", "--disable-extensions", f"--user-data-dir={profile}"]
            }
            # Optional portable Chrome (same variable the CLI honours).
            binary = os.environ.get("MESSENGER_CHROME_BINARY", "").strip()
            if binary:
                chrome_options["binary"] = binary
            result = request(base + "/session", {
                "capabilities": {"alwaysMatch": {"browserName": "chrome",
                                                 "goog:chromeOptions": chrome_options}}
            })
            session = base + "/session/" + result["sessionId"]
            run_fixture(session)
            request(session, method="DELETE")
            session = None
        print("PASS: real headless Chrome; multiline composition, exactly one synthetic send, outgoing confirmation, no Facebook requests")
    finally:
        if session:
            try:
                request(session, method="DELETE")
            except OSError:
                pass
        process.terminate()
        try:
            process.wait(timeout=10)
        except subprocess.TimeoutExpired:
            process.kill()
            process.wait(timeout=5)


def run_fixture(session):
    html = '''<main role="main"><div role="log"></div><section role="region">
    <div role="textbox" contenteditable="true"></div>
    <button aria-label="Press enter to send" onclick="send()">Send</button></section></main>
    <script>let sends=0;function send(){sends++;let c=document.querySelector('[role=textbox]');
    let row=document.createElement('div');row.setAttribute('aria-label','Enter, Message sent now by You: '+c.innerText);
    document.querySelector('[role=log]').append(row);c.innerText='';}</script>'''
    request(session + "/url", {"url": "data:text/html;charset=utf-8," + quote(html)})
    script = Path("src/browser/composer.js").read_text(encoding="utf-8")
    text = "Hello po!\nAvailable pa?\nSalamat!"
    prepared = request(session + "/execute/sync", {"script": script, "args": ["prepare", text]})
    assert prepared["ok"], "Composer preparation failed"
    assert request(session + "/execute/sync", {"script": "return sends;", "args": []}) == 0
    submitted = request(session + "/execute/sync", {"script": script, "args": ["submit", text]})
    assert submitted["ok"], "Synthetic submission failed"
    assert request(session + "/execute/sync", {"script": "return sends;", "args": []}) == 1
    count = request(session + "/execute/sync", {"script": Path("src/browser/outgoing.js").read_text(encoding="utf-8"), "args": [text]})
    assert count == 1, "Outgoing confirmation failed"
    rejected = request(session + "/execute/sync", {"script": script, "args": ["submit", text]})
    assert not rejected["ok"], "Empty composer should not resubmit"


def request(url, data=None, method=None):
    payload = None if data is None else json.dumps(data).encode("utf-8")
    req = Request(url, data=payload, method=method, headers={"Content-Type": "application/json"})
    with urlopen(req, timeout=45) as response:
        value = json.load(response)["value"]
    if isinstance(value, dict) and value.get("error"):
        raise RuntimeError("Synthetic browser operation failed: " + value["error"])
    return value


if __name__ == "__main__":
    main()
