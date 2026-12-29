# 6. The engine never calls a model

Accepted, 2026-12-28

## Context

An application for agents could contain one: hold an API key, read scans, propose ancestors. People who research with agents already have one, with its own subscription, permissions and memory, and models change faster than genealogy.

## Decision

pramen provides knowledge and tools through MCP and a CLI. It contains no prompts, keys or provider SDKs. Whatever can be computed, such as spelling variants, scan numbers and contradictions, is computed here, so that no model has to guess it.

## Consequences

- Works with any agent, runs offline, costs nothing to run, and family data goes nowhere by itself.
- No "transcribe this" button in the UI. A person asks their agent, which does the reading.
- The quality of the results depends on an agent we do not control. Tool descriptions, error messages and checks are our only influence, so they get the care of a user interface.
- An agent may send what it reads to its provider. That is between the user and their agent, and the documentation has to say so.
