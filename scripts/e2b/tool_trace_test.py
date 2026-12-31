"""Verify recording, isolated replay, and active execution against a configured envd."""
import argparse
import base64
import json
import time
import uuid
from urllib.error import HTTPError
from urllib.request import Request, urlopen


def verify(gateway, user):
    unix_user = base64.b64encode(f"{user}:".encode()).decode()
    path = "/tmp/agent-cassette-test-" + uuid.uuid4().hex

    def request(method, route, body=None):
        data = json.dumps(body).encode() if body is not None else None
        headers = {"Content-Type": "application/json", "Authorization": "Basic " + unix_user}
        with urlopen(Request(gateway + route, data, headers, method=method), timeout=30) as response:
            return json.load(response)

    def session(mode, **options):
        return request("POST", "/internal/tool/sessions", {"mode": mode, **options})

    def fs(session, method):
        return request("POST", session["endpoint"] + "/filesystem.Filesystem/" + method, {"path": path})

    def process(session):
        # Start stays in flight while SendInput addresses the PID in its first event.
        start = {"process": {"cmd": "/bin/sh", "args": ["-c", "read value; echo \"$value\""]}, "stdin": True}
        message = json.dumps(start).encode()
        call = Request(gateway + session["endpoint"] + "/process.Process/Start",
                       b"\0" + len(message).to_bytes(4, "big") + message,
                       {"Content-Type": "application/connect+json", "Authorization": "Basic " + unix_user})
        with urlopen(call, timeout=15) as stream:
            def frame():
                header = stream.read(5)
                assert len(header) == 5
                return header[0], json.loads(stream.read(int.from_bytes(header[1:], "big")))
            flag, event = frame()
            assert flag == 0
            pid = event["event"]["start"]["pid"]
            encoded = base64.b64encode(b"trace-test\n").decode()
            request("POST", session["endpoint"] + "/process.Process/SendInput",
                    {"process": {"pid": pid}, "input": {"stdin": encoded}})
            output = bytearray()
            while True:
                flag, message = frame()
                if flag == 2:
                    assert "error" not in message, message
                    break
                data = message["event"].get("data", {})
                output.extend(base64.b64decode(data.get("stdout", "")))
            assert output == b"trace-test\n", output
        return pid

    def close(session):
        request("DELETE", "/internal/tool/sessions/" + session["id"])

    forward = session("forward")
    try:
        record = session("record")
        fs(record, "MakeDir")
        entry = fs(record, "Stat")
        pid = process(record)
        close(record)
        trace = record["trace_id"]
        assert request("GET", "/internal/tool/traces/" + trace)["calls"] == 4
        fs(forward, "Remove")
        replay = session("replay", trace_id=trace, event_interval_ms=20)
        start = time.monotonic()
        fs(replay, "MakeDir")
        assert fs(replay, "Stat") == entry
        assert time.monotonic() - start >= 0.04
        assert process(replay) == pid
        close(replay)
        try:
            fs(forward, "Stat")
        except HTTPError as error:
            assert error.code == 404
        else:
            raise AssertionError("response replay created a real directory")
        run = request("POST", "/internal/tool/runs", {"trace_id": trace, "fixed_interval_ms": 10, "concurrency": 2})
        deadline = time.monotonic() + 30
        while time.monotonic() < deadline:
            status = request("GET", "/internal/tool/runs/" + run["id"])
            if status["state"] == "finished":
                break
            time.sleep(0.05)
        assert status["state"] == "finished" and status["completed"] == 4 and status["errors"] == 0, status
        assert fs(forward, "Stat")["entry"]["path"] == path
    finally:
        try:
            fs(forward, "Remove")
        except HTTPError as error:
            if error.code != 404:
                raise
        finally:
            close(forward)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("gateway", help="running Agent Cassette HTTP origin")
    parser.add_argument("--user", default="user", help="sandbox Unix user")
    args = parser.parse_args()
    verify(args.gateway.rstrip("/"), args.user)
