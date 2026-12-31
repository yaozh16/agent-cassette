# Agent Cassette Release Notes

## v0.1.1

- Record and replay OpenAI and Anthropic streams, MCP tool calls, E2B sandbox operations and HTTP requests.
- Run weighted AgentENV workloads for full trace cycles or fixed time windows. Compare task duration, throughput and resource usage across runs.
- Measure sandbox creation, pause, resume and deletion latency separately.
- Review saved job reports after restarting the gateway and remove completed jobs when you no longer need them.

The Linux installer installs both `agent-cassette` and `agent-cassette-web` on x86-64 and ARM64. The Web UI includes the React console and help pages. You can run it without Node.js or a source checkout.

After installing, create a configuration file and start the gateway.

```sh
agent-cassette gen-config config.toml
agent-cassette -c config.toml
```

In another terminal, run `agent-cassette-web` as the same user and open `http://127.0.0.1:8081`.
