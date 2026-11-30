# One Number Is Not a Benchmark: Access-Pattern, Cache-State and Working-Set Effects in Memory-Mapped Stores

Draft, 2026-11-29. Exported from the working Claude Doc; Abstract (before Section 1) and Section 5 (Results) are not written yet and wait for the benchmark data in `results.csv`.

<!-- TODO: Abstract (problem, method, three headline findings, what a reader should do differently) -->

## 1 Introduction

A single throughput figure such as "1.35 ns per lookup" can describe a sequential memory copy, a random read from disk, or pure arithmetic, and the number alone does not say which. Memory-mapped stores invite this confusion, because a mapped file looks like an array whatever the OS does underneath.

This paper studies one concrete case. A public research repository reports per-lookup costs for a 100 GB store of 8-byte records, accessed through procedural address computation, a pinned RAM array, a memory-mapped file and positioned reads (the Asolaria room store, repository JesseBrown1980/Asolaria-VS-GOOGLE-Willow-chip, https://github.com/JesseBrown1980/Asolaria-VS-GOOGLE-Willow-chip, commit 11e5388 of 2026-11-04). Its headline mapped-store figure is 1.35 ns per record, and its comparison tables rank access methods by ratios of up to seven orders of magnitude. Reading the benchmark source shows that the headline sweep is sequential, covers under 1% of the store, and reports aggregate time divided by total records across eight threads. The repository's own guide separately reports 31-34 ns for random mapped reads and 10-12 ms for cold random reads on a hard disk, so the information to interpret the headline exists, but it is spread across documents.

We do not treat this as a mistake to expose. We treat it as a typical, well-documented instance of a general reporting problem, and we measure how far the number moves when each hidden factor is varied one at a time.

**Contributions.**

1. A taxonomy of the factors a lookup-rate figure silently depends on: access pattern, working-set size, cache state, concurrency, and whether the metric is latency or throughput.
2. `roombench`, a small std-only Rust harness that runs one fixed workload under three access methods (`pread`, `mmap`, procedural computation) across all of those factors, with dependent-chain latency measurement and verified results.
3. A factorial measurement study on commodity hardware, with results across the in-cache, in-RAM and larger-than-RAM regimes (Section 5).
4. A short reporting checklist for memory-store and mapped-I/O performance claims (Section 6).

The harness, raw CSV and analysis scripts are released as an artifact (Section 9).

## 2 Case study: what the headline numbers measure

The benchmark under study checks that each 8-byte record equals an invertible mix of its index, and times how long that takes under four access methods. We read the benchmark source (`willow_room_bench.rs`) and the repository's host guide, and summarise below what each reported figure corresponds to in code. The first three rows are our reading of the code, not a claim about the authors' intent.

| Reported figure | What the code does | What it measures |
| --- | --- | --- |
| 0.87 ns per record (procedural) | Eight threads loop over consecutive indices, computing the mix and its inverse; no memory is read. 139 ms over 160 M records. | Arithmetic throughput. Wall time divided by total records, so about 7 ns per record per thread, not a latency. |
| 1.13 ns per record (RAM array) | A 3.2 GiB array is filled once, then swept in index order. | Sequential streaming bandwidth, which hardware prefetch favours. |
| 1.35 ns per record (mapped store) | Each shard is read from its middle in 64 KB batches, in order, 800,000 records (6.4 MB) per shard across 125 shards. 134.6 ms over 100 M records. | Sequential copy from the file cache plus arithmetic, over 0.8% of the 100 GB store. |
| 31-34 ns per record (host guide) | Random reads from a mapped, warmed 800 MB sector. | Random, in-RAM access: the first figure in this table that reflects a lookup. |
| 3,334 ns per record (host guide) | Random 8-byte positioned reads on a warm sector. | Per-syscall cost on a warm file cache. |
| 10-12 ms per record (host guide) | Random reads across the full store with a cold cache on a laptop hard disk. | Seek latency of the storage device. |

The headline table then expresses speed-ups of up to 7.6 million times by dividing the 1.35 ns sequential figure by the 10 ms cold-seek figure. Those two numbers differ in access pattern, cache state, working set and storage device at once, so the ratio cannot be attributed to any one of them. This is the core problem the rest of the paper addresses: separate the factors, vary one at a time, and report what each one costs.

## 3 Methodology

We fix the workload and vary the factors that the case study showed to be entangled. The workload is the one under study: a store of N 8-byte records where record n holds a bijective 64-bit mix of n, and a lookup fetches record n and verifies that the inverse mix recovers n. Every run reports the number of failed verifications, which must be zero, and an XOR digest of the loaded values so the loads cannot be optimised away.

**Access methods.** `pread` issues one positioned 8-byte read per lookup. `mmap` loads directly from a read-only shared mapping, with the sequential advice hint for sequential runs and the random hint otherwise. `proc` computes the mix from the index and reads no storage, as the procedural baseline.

| Factor | Levels |
| --- | --- |
| Access pattern | sequential; fixed stride of 521 records (4,168 B); uniform random (xorshift64\*); hot set (80% of accesses to a 5% region) |
| Working set | 4 MiB (cache-resident), 256 MiB, 4096 MiB (larger than usable RAM on the test machine) |
| Cache state | warm (pre-read through the file or touched page by page) and cold (cache dropped before the run) |
| Threads | 1 and 4 for throughput; 1 for latency |
| Metric | throughput (independent lookups) and latency (dependent chain) |

**Latency versus throughput.** In throughput mode lookups are independent, so the CPU can overlap them and the prefetcher can run ahead. In latency mode each address is computed from an opaque zero ANDed with the previously loaded value. The result of the AND is always zero at run time, but the compiler cannot know that, so each load must complete before the next address exists. This measures the cost of one access rather than the rate of many.

**Timing.** Throughput runs time the whole loop. Latency runs time batches of 32 dependent lookups and record the per-lookup mean of each batch, which keeps timer overhead small and avoids the coarse clock resolution of Apple Silicon. Reported latency percentiles are therefore percentiles of batch means, not of single lookups, and understate true tail latency.

**Cache control.** Warm runs read the whole working set first. Cold runs drop the file cache before each run: on macOS by running `purge` between runs, on Linux by `posix_fadvise(DONTNEED)`. Cold runs use far fewer lookups (20,000 random, 200,000 sequential) because each costs microseconds to milliseconds. We record how each run's cache state was produced.

**Repetitions and reporting.** Each condition is run three times. We report the median and the range, and keep every raw row.

## 4 Experimental setup

All results come from one machine, an Apple MacBook Air (arm64) running macOS, with a 4 GiB store file on its internal SSD. The table lists what must be stated for the results to be interpretable. Items marked TO FILL are read off the machine before submission.

| Item | Value |
| --- | --- |
| Machine | MacBook Air, Apple silicon (arm64); model and year TO FILL |
| Memory | TO FILL (GiB); the 4096 MiB working set exceeded usable RAM in practice, see Section 5 |
| Storage | Internal SSD; capacity and free space TO FILL |
| OS | macOS, version TO FILL |
| Toolchain | Rust stable, `cargo build --release`, no external crates |
| Store | 4096 MiB file of 536,870,912 records, created by `roombench make` |
| Conditions | 3 methods x 4 patterns x 3 working sets x thread/mode combinations x warm/cold, 3 repetitions (540 runs) |
| Machine state | plugged in, display awake, other applications closed, `caffeinate` active |

A second platform, ideally Linux on x86 with both an SSD and a spinning disk, is needed to separate effects of the operating system and device from effects of the access method. We discuss this limitation in Section 7.

## 5 Results

<!-- TODO: tables and figures from results.csv, written after the benchmark run completes -->

## 6 Discussion: what each number does and does not show

The findings from Section 5 will be summarised here once the data is in. The checklist below does not depend on them. A performance claim for a memory or mapped-I/O store should state:

1. **Access pattern.** Sequential, strided, random or skewed, and the distribution if skewed.
2. **Working set versus store size.** The fraction of the store touched, and its size relative to cache levels and free RAM.
3. **Cache state.** How it was produced (pre-read, dropped, purged), and whether the device or controller cache was bypassed.
4. **Metric.** Per-lookup latency from a dependent chain, or throughput of independent lookups, never one labelled as the other. Say whether time per lookup is wall time divided by total lookups across threads.
5. **Concurrency.** Thread count, and whether threads share or partition the data.
6. **Baseline fairness.** Whether compared methods differ in more than one factor at once. A ratio between figures from different regimes needs a stated reason.
7. **Hardware and OS.** CPU, RAM, storage device, filesystem, page size, OS version.
8. **Verification and spread.** That results were checked for correctness, and the median and range over repeated runs.

## 7 Threats to validity and limitations

Our conclusions are limited by the following.

- **One machine and one OS.** Page size, readahead policy, cache management and SSD behaviour differ across systems. The Apple silicon page size is 16 KiB, not 4 KiB. Results may not transfer to x86 Linux or Windows.
- **No spinning disk.** The case study's cold figure comes from a laptop hard disk. We cannot reproduce that device on this machine, so we do not re-measure the seek-bound end of the range.
- **Cold-cache control is imperfect.** On macOS, `purge` empties the unified buffer cache but we cannot inspect the result, and the drive and controller keep their own caches. Cold figures are upper-bound estimates of uncached cost.
- **Memory pressure.** When the working set exceeds free RAM, results include paging and are sensitive to other processes. We report this regime separately and do not label it warm.
- **Latency percentiles.** Percentiles are over batch means of 32 lookups, so they hide single-lookup tails.
- **Synthetic workload.** The verify-by-inverse-mix workload adds a fixed arithmetic cost per lookup. A raw-load variant is available (`--verify 0`), but real applications differ in their access distributions.
- **Secondary source.** Our account of the original benchmark rests on reading its published source and documents, not on running it on the original hardware.

## 8 Related work

This section is a scaffold. The works below are from memory and every citation must be checked against the original before submission; additional sources are needed in each area.

- **mmap versus explicit I/O.** Crotty, Leis and Pavlo argue that memory-mapped files are a poor fit for database systems because of page-cache control, I/O stalls and scalability limits (CIDR 2022, "Are You Sure You Want to Use MMAP in Your Database Management System?"). The host guide of the studied repository also cites work on mmap with working sets larger than memory and on FlashMap.
- **Benchmark methodology.** Mytkowicz et al. show that innocuous setup choices can bias measured performance (ASPLOS 2009, "Producing Wrong Data Without Doing Anything Obviously Wrong"). Georges et al. argue for statistically rigorous performance evaluation (OOPSLA 2007).
- **Latency versus throughput measurement.** Pointer-chasing and dependent-load microbenchmarks are the standard way to expose memory latency that out-of-order execution and prefetching otherwise hide. TO ADD: canonical references.
- **Cache and storage characterisation.** TO ADD: work on page-cache behaviour, readahead and SSD random-read performance under memory pressure.

## 9 Conclusion and artifact availability

A lookup-rate figure is only meaningful together with its access pattern, working set, cache state, concurrency and metric. Our factorial study quantifies how much each factor moves the number for one fixed workload (conclusions to be written from Section 5).

The harness, build instructions, raw CSV and analysis scripts are available at https://github.com/prashant4nov/roombench under MIT OR Apache-2.0. The workload, toolchain and run script are fixed, and every result row carries the cache-control method used.
