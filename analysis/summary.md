# roombench summary (540 rows, 180 conditions)

Failed verifications (must be 0): 0

Minimum repetitions per condition: 3

## Warm, 1 thread, throughput: ns per lookup (median)

| Working set (MiB) | Pattern | proc | mmap | pread |
| --- | --- | --- | --- | --- |
| 4 | seq | 1.9 | 1.9 | 319 |
| 4 | stride | 2.2 | 2.2 | 328 |
| 4 | rand | 3.5 | 3.5 | 339 |
| 4 | hot | 4.9 | 4.7 | 335 |
| 256 | seq | 2.0 | 1.9 | 320 |
| 256 | stride | 2.2 | 11.3 | 419 |
| 256 | rand | 3.3 | 11.7 | 418 |
| 256 | hot | 4.7 | 9.9 | 377 |
| 4096 | seq | 1.9 | 14.1 | 333 |
| 4096 | stride | 2.2 | 13,528 | 8,334 |
| 4096 | rand | 3.3 | 65,528 | 79,545 |
| 4096 | hot | 4.7 | 15,400 | 50,049 |

## Warm, 1 thread, dependent-chain latency: p50 of batch means, ns

| Working set (MiB) | Pattern | proc | mmap | pread |
| --- | --- | --- | --- | --- |
| 4 | seq | 6.5 | 1.3 | 311 |
| 4 | stride | 6.5 | 9.1 | 336 |
| 4 | rand | 6.5 | 9.1 | 335 |
| 4 | hot | 6.5 | 7.8 | 337 |
| 256 | seq | 6.5 | 1.3 | 315 |
| 256 | stride | 6.5 | 100 | 414 |
| 256 | rand | 6.5 | 99.0 | 422 |
| 256 | hot | 6.5 | 48.2 | 397 |
| 4096 | seq | 6.5 | 1.3 | 326 |
| 4096 | stride | 6.5 | 9,383 | 8,005 |
| 4096 | rand | 6.5 | 62,352 | 68,979 |
| 4096 | hot | 6.5 | 10,908 | 47,154 |

## Cold, 1 thread, throughput: ns per lookup (median)

| Working set (MiB) | Pattern | mmap | pread |
| --- | --- | --- | --- |
| 4 | seq | 19.6 | 333 |
| 4 | stride | 693 | 1,127 |
| 4 | rand | 1,715 | 1,692 |
| 4 | hot | 1,569 | 2,276 |
| 256 | seq | 14.9 | 329 |
| 256 | stride | 12,078 | 13,515 |
| 256 | rand | 63,217 | 74,955 |
| 256 | hot | 23,582 | 25,708 |
| 4096 | seq | 17.2 | 331 |
| 4096 | stride | 12,984 | 12,593 |
| 4096 | rand | 108,556 | 105,502 |
| 4096 | hot | 80,962 | 81,255 |

## Thread scaling, warm, random, 256 MiB: million lookups/s in total (median)

| Method | 1 thread | 4 threads | Speed-up |
| --- | --- | --- | --- |
| proc | 306 | 1,049 | 3.4x |
| mmap | 85.4 | 265 | 3.1x |
| pread | 2.4 | 3.2 | 1.3x |

## Largest run-to-run spread (max/min over repetitions), top 8

| Condition (method, pattern, mode, threads, ws MiB, cache) | max/min |
| --- | --- |
| pread, hot, tput, 1, 256, cold | 8.82 |
| pread, rand, tput, 4, 4096, cold | 2.54 |
| proc, stride, lat, 1, 4, warm | 2.52 |
| pread, seq, tput, 4, 4096, warm | 2.14 |
| mmap, stride, tput, 1, 4, cold | 2.06 |
| mmap, seq, tput, 1, 256, cold | 1.95 |
| proc, seq, tput, 1, 4, warm | 1.87 |
| pread, hot, tput, 1, 4, cold | 1.85 |
