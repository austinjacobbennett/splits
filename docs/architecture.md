# Architecture Overview

> Keep this document high-level and current (1–2 pages max).
> Record *why* specific trade-offs were chosen in [`docs/adr/`](adr/README.md).

## 1. System Purpose

`<Two to three sentences describing what this system does, who uses it, and its primary non-functional constraints (latency, consistency, security, compliance).>`

## 2. High-Level Diagram

```mermaid
flowchart LR
    Client["Client / Caller"] --> API["API / Entry Layer"]
    API --> Domain["Core Domain Logic"]
    Domain --> Store["Data Store / External Services"]
```

## 3. Components & Boundaries

| Component | Location | Responsibility | Must NOT Depend On |
| :--- | :--- | :--- | :--- |
| `<Entry / API>` | `<src/api/>` | `<Input validation, auth, transport>` | `<Direct DB schema details>` |
| `<Core Domain>` | `<src/domain/>` | `<Business rules and invariants>` | `<HTTP / CLI frameworks>` |
| `<Adapters / IO>` | `<src/infra/>` | `<DB, queues, third-party APIs>` | `<UI / presentation layer>` |

## 4. Key Data Flows

1. **`<Primary Read/Write Flow>`:** `<Client -> validation -> domain logic -> persistence -> response>`
2. **`<Background / Async Flow>`:** `<Trigger -> worker -> idempotency check -> side effects>`

## 5. System Invariants & Failure Modes

- **Invariant:** `<e.g., Every mutating request is idempotent via Idempotency-Key.>`
- **Failure Mode:** `<e.g., If downstream X is unreachable, fail closed / return cached fallback.>`
- **Observability:** `<Where logs, metrics, and traces live; correlation ID convention.>`
