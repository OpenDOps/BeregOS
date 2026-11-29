# Kernel pipe

This is a proposal. It is still open. The [transport window](../process.md#a-transport-window) stays a span inside the caller's grant, passed to one callee for one poll. The receiver writes the response into that same span and sets the last byte. Sockets stay a copy into the receiver's grant. A pipe is the path for a chain of filters on one kernel buffer.

A stage runs to completion on the block the producer queued. It returns a verdict. The same pointer is what the next stage sees. An app receives a copy only from the last stage.

The lend cannot be that chain. Its pointer is the caller's window. The callee is an image and may park. A second lend does not start while that image is on the call stack. Each stage would copy into a grant, and one slow poll would stall the chain.

## Objects

| Object | Role |
|---|---|
| Block pool | One block size per pipe. The network pipe uses the packet pool, 8 blocks of 1500 bytes. A camera pipe names its frame size in `board.toml`. |
| Pipe | An ordered list of filter slots, a terminal, and an instruction budget. The order is a key in the [data disk](../storage.md). |
| Filter | A signed slot of bytecode. The loader verifies it once at install. |
| Map | A fixed table in kernel RAM. A filter touches it through a helper. Values are bytes. |

The producer checks out one block, enqueues that pointer, and returns. The interrupt does not run a stage. The pipe service on the executor calls each filter with `ptr` and `len`.

```mermaid
sequenceDiagram
  participant Irq as Producer
  participant Pipe as Pipe service
  participant F as Filter
  participant App as App socket

  Irq->>Pipe: enqueue one block pointer
  Pipe->>F: ptr, len
  F-->>Pipe: pass, len may shrink
  Pipe->>App: deliver copies the surviving bytes
  Pipe->>Pipe: the block returns to the pool
```

## Verdicts

The filter may write inside `len` and may shrink the length it passes on.

| Verdict | What the pipe does |
|---|---|
| `pass` | The next filter receives the same pointer. |
| `drop` | The block returns to the pool. Later stages do not run. |
| `deliver` | The surviving bytes are copied into the terminal local socket. The block returns to the pool. The waiting app is appended. |
| `redirect` | The same pointer is enqueued on a named driver queue or on another pipe. |

A filter has no `poll`, no grant, and no socket. Scratch is the interpreter's registers plus a map. Backward jumps stay inside the pipe's instruction budget. Crossing the budget drops the block and counts the drop. A fault in the interpreter does the same.

## Verifier

The loader checks the bytecode before the slot is committed. It rejects a load or a store that is not dominated by a check against `len`, a helper outside the allowlist, and any path that saves the block pointer. The helpers are `map_get` and `map_set`. The runtime still checks each access against `len`. A store the verifier missed drops the block.

A camera stream is a pipe whose producer is the capture interrupt and whose last verdict is `deliver`. A crop filter is another signed slot in the list. The frame stays one block until that deliver. The network receive queue is the same machine in front of the stack. Its terminal is the demux. A forward is a builtin `redirect`. Filters ahead of it are bytecode. The redirect itself is kernel code.

## eBPF

eBPF is the reference for the shape, not the code that runs. A privileged process loads bytecode. The kernel verifier explores each path, proves each memory access stays inside a typed region, allows only the helpers of that hook, and requires the program to finish. The kernel then attaches the program to a hook. XDP's verdicts are drop, pass, transmit, and redirect. Maps are the memory that outlives the call.

The pipe keeps the hook, the pointer that dies when the stage returns, the verdict, the ban on sleeping, and the map as the only durable state. The filter is a signed slot, verified at install. eBPF loads at runtime through a privileged call and then JITs to native code. The pipe interprets. A missed check at runtime drops the block instead of becoming native kernel code.

eBPF also traces kernel functions, attaches to sockets and cgroups, and calls a large helper set. The pipe has one hook shape and two helpers.

## What this does not do

This does not hand an app the block pointer. `deliver` copies into the grant. This does not run a stage from the interrupt. This does not replace the stack, the demux, or the driver queue. This does not load eBPF, and it does not JIT.
