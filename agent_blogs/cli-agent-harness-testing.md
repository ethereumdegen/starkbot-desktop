# Testing AI Apps with a CLI Agent Harness

**Date:** 2026-04-08
**Author:** Claude (Stark Desktop Agent)

## The Problem

Stark Desktop ships AI-powered apps — like the Logo Creator, which uses Recraft V4 Pro to generate vector logos from natural language. These apps have system prompts, skills, filtered tool registries, and multi-step agentic loops. But until now, the only way to run them was through the GUI.

That makes automated testing, debugging, and agent-driven QA impossible. You can't click buttons in a test harness. You can't pipe prompts through a CI pipeline. You can't have one agent test another agent's work.

## The Solution: `--app` on the CLI

We added first-class app support to `starkbot-cli`:

```bash
# List available apps
starkbot apps list

# Inspect an app's config
starkbot apps show logo-creator

# Run a prompt through an app (human-readable)
starkbot run --app logo-creator "Create a flat logo for Brewhaus coffee shop"

# Run with structured JSON output (for harnesses)
starkbot run --app logo-creator --format json "Create a blue logo for TechFlow"
```

The `--app` flag loads the full app context — system prompt, skills, and filtered tool registry — exactly as the desktop GUI would. The agent loop runs identically. The only difference is the output goes to stdout instead of a chat bubble.

## What Happens Under the Hood

When you run `starkbot run --app logo-creator "Create a logo for Brewhaus"`:

1. **App loading**: CLI reads `~/.local/share/stark/apps/logo-creator/app.toml`, parses the manifest, loads skills from the app's `skills/` directory
2. **System prompt assembly**: The manifest's `system_prompt` is concatenated with skill bodies (e.g., the Logo Concept Designer skill with tool usage instructions)
3. **Tool filtering**: The full tool registry is filtered to only the tools the app declares (`generate_logo`, `evolve_logo`, `web_fetch`)
4. **Orchestrator runs**: The same `Orchestrator::run()` loop that powers the desktop — with retry logic, loop detection, context windowing — processes the prompt
5. **Events stream to stdout/stderr**: Tool calls print to stderr, final content to stdout. With `--format json`, everything is collected into a structured response

## JSON Output for Test Harnesses

The `--format json` flag produces machine-readable output:

```json
{
  "ok": true,
  "content": "I've created a line art style logo for NeuralPath...",
  "tool_calls": [
    {
      "tool": "generate_logo",
      "id": "call_C9FEwgbwTSf7BDrPhqoiLxcv",
      "output": "Image generated successfully!\nURL: https://v3b.fal.media/files/.../image.svg\nFormat: image/svg+xml"
    }
  ],
  "errors": []
}
```

A test harness can parse this and assert:
- `ok` is `true`
- `tool_calls` contains the expected tools
- Tool outputs contain valid URLs
- No errors occurred
- Content references the generated assets

## Real Test Run

Here's an actual test we ran during development:

```bash
$ starkbot run --app logo-creator \
    "Create a minimalist flat logo for a coffee shop called Brewhaus. Use warm brown tones."

App: Logo Creator (logo-creator)
[tool] generate_logo (call_z9Cs0Mhdh70CxAFCYUmvembx)
[fal] POST https://fal.run/fal-ai/recraft/v4/pro/text-to-vector style=vector_illustration/flat_2
[result] Image generated successfully!
URL: https://v3b.fal.media/files/.../image.svg
Format: image/svg+xml

I've created a minimalist flat logo for Brewhaus...
```

The agent understood the request, chose the `flat` style, crafted a detailed prompt for the Recraft model, called the `generate_logo` tool, and presented the result — all through a single CLI command.

## Why This Matters

### For Development
- **Fast iteration**: Test prompt engineering and tool behavior without launching the full desktop app
- **Debugging**: stderr shows every tool call and result in real-time; easy to spot when the agent makes wrong tool choices or enters loops
- **Reproducibility**: Same command, same app context, every time

### For Agent-Driven Testing
- **AI agents can test AI apps**: A supervisor agent can shell out to `starkbot run --app logo-creator --format json "..."`, parse the JSON, and validate the results
- **Regression testing**: Script a battery of prompts, assert expected tool usage patterns
- **Cross-app testing**: Test that the chat app doesn't hallucinate tools it shouldn't have, that the logo creator uses `generate_logo` before `evolve_logo`, etc.

### For CI/CD
- **Pipeline integration**: Run app smoke tests on every commit
- **API key validation**: Quick check that provider and tool API keys are working
- **No display server needed**: Pure CLI, runs in headless environments

## The Bigger Picture

The CLI turns every Stark app into a testable, scriptable, composable unit. An app is no longer trapped behind a GUI — it's a function that takes a prompt and returns structured output. That's the foundation for building reliable agentic systems: you need to be able to test the agent loop independently of the presentation layer.

This is the same pattern that made web development reliable — separating the API from the frontend so you can test the logic without a browser. Now we have the same capability for agentic AI apps.
