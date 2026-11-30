# roombench

Standalone, std-only Rust benchmark. Measures what a "rooms/s" figure depends on.
Same workload as the Asolaria room check (stub = mix(n ^ SEED), verified by unmix) under:

| factor | levels |
|---|---|
| method | `pread` (syscall/room), `mmap` (direct load), `proc` (compute, no storage) |
| pattern | `seq`, `stride` (521 rooms), `rand`, `hot` (80% of accesses to 5% of the set) |
| working set | `--ws-mib` (4 MiB fits cache ... larger than RAM) |
| cache | `warm` (pre-touched) / `cold` (Linux: fadvise DONTNEED; macOS: run `sudo purge`) |
| threads | `--threads N` |
| mode | `tput` (independent ops) / `lat` (address depends on previously loaded value) |

`lat` percentiles are over batches of 32 dependent ops (amortises timer cost, which on
Apple Silicon is ~42 ns resolution), so p99/p999 are batch-mean tails, not single-op tails.

## Use
    cargo build --release
    ./target/release/roombench make rooms.bin 4096          # creates a 4 GiB store
    ./target/release/roombench run --file rooms.bin --method mmap --pattern rand \
        --mode lat --ws-mib 256 --ops 640000 --cache warm
    SIZES="4 256 4096" THREADS="1 4" REPS=3 ./run_matrix.sh   # full matrix -> results.csv

Use a store larger than RAM (e.g. 2x) for the out-of-memory case; set `SIZES` accordingly.
Fields: `ns_per_op_per_thread` is per-thread service time; `mops_total` is aggregate throughput.
`bad` must be 0 (verification failures). `xor` is a result digest that keeps loads live.

## Caveats (state these in the paper)
- Run on an idle machine, plugged in, no thermal throttling; record CPU, RAM, OS, filesystem, storage type.
- Report medians over reps and the spread. Sandboxes/VMs give unrepresentative numbers.
- macOS: mmap cold state is only as cold as `purge` makes it; Linux: also compare with `echo 3 > /proc/sys/vm/drop_caches` (root).
- `--verify 0` isolates raw load cost from the unmix ALU work.

## License

Licensed under either of MIT ([LICENSE-MIT](LICENSE-MIT)) or Apache-2.0 ([LICENSE-APACHE](LICENSE-APACHE)), at your option.
