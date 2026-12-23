# Rust and Blood, compared

Measured on 22 December 2026: Ryzen AI 9 HX 370, 27 GB RAM, Linux 7.3 (CachyOS); rustc 1.100.0 with
the repo's release profile, Blood 0.0.19 with its default release build. The machine was in normal
use, so treat differences under about 10% as noise. Best of 3 rounds of 3 runs, 8 GB of address
space per process. Rerun with `bench/run.py`.

- **rust**: this repo's engine with fend-core 1.5.9 from crates.io.
- **rust-tuned**: the same with the cleanups the port made applied to a copy of fend-core (not in
  this repo). It shows what is due to the algorithm and what to the language.
- **blood**: `blood/`.

"Edit line 1" changes a value that every later line depends on, so everything recalculates.

| sheet | engine | from scratch | edit line 1 | edit last line | unchanged | peak memory | same results |
|---|---|--:|--:|--:|--:|--:|---|
| bignum-300 | rust | 133 ms | 117 ms | 741 µs | 16 µs | 13 MB | yes |
| bignum-300 | rust-tuned | 69.2 ms | 69.7 ms | 179 µs | 15 µs | 13 MB | yes |
| bignum-300 | blood | 30.8 ms | 31.4 ms | 143 µs | 14 µs | 11 MB | yes |
| chain-1000 | rust | 20.8 ms | 22.7 ms | 253 µs | 19 µs | 33 MB | yes |
| chain-1000 | rust-tuned | 12.5 ms | 14.9 ms | 219 µs | 17 µs | 31 MB | yes |
| chain-1000 | blood | 10.6 ms | 9.1 ms | 122 µs | 9 µs | 25 MB | yes |
| chain-5000 | rust | 190 ms | 255 ms | 1.3 ms | 100 µs | 678 MB | yes |
| chain-5000 | rust-tuned | 130 ms | 181 ms | 1.4 ms | 101 µs | 632 MB | yes |
| chain-5000 | blood | 120 ms | 117 ms | 686 µs | 55 µs | 529 MB | yes |
| chain-10000 | rust | 846 ms | 878 ms | 7.1 ms | 215 µs | 2690 MB | yes |
| chain-10000 | rust-tuned | 470 ms | 628 ms | 6.3 ms | 228 µs | 2499 MB | yes |
| chain-10000 | blood | 429 ms | 422 ms | 2.9 ms | 115 µs | 2070 MB | yes |
| chain-20000 | rust | out of memory | | | | | |
| chain-20000 | rust-tuned | out of memory | | | | | |
| chain-20000 | blood | out of memory | | | | | |
| fanout-1000 | rust | 28.3 ms | 28.7 ms | 112 µs | 16 µs | 18 MB | yes |
| fanout-1000 | rust-tuned | 12.0 ms | 12.9 ms | 91 µs | 17 µs | 19 MB | yes |
| fanout-1000 | blood | 8.3 ms | 8.1 ms | 62 µs | 8 µs | 14 MB | yes |
| fanout-5000 | rust | 182 ms | 203 ms | 483 µs | 97 µs | 320 MB | yes |
| fanout-5000 | rust-tuned | 96.9 ms | 119 ms | 465 µs | 103 µs | 320 MB | yes |
| fanout-5000 | blood | 76.3 ms | 73.5 ms | 274 µs | 45 µs | 263 MB | yes |
| fanout-10000 | rust | 475 ms | 557 ms | 2.3 ms | 200 µs | 1255 MB | yes |
| fanout-10000 | rust-tuned | 276 ms | 370 ms | 2.3 ms | 220 µs | 1255 MB | yes |
| fanout-10000 | blood | 236 ms | 226 ms | 1.2 ms | 88 µs | 1053 MB | yes |
| fanout-20000 | rust | 1587 ms | 1901 ms | 8.4 ms | 435 µs | 4980 MB | yes |
| fanout-20000 | rust-tuned | 1091 ms | 1469 ms | 7.9 ms | 442 µs | 4980 MB | yes |
| fanout-20000 | blood | 798 ms | 759 ms | 3.1 ms | 269 µs | 4127 MB | yes |
| mixed-1000 | rust | 50.0 ms | 53.3 ms | 165 µs | 16 µs | 35 MB | yes |
| mixed-1000 | rust-tuned | 25.0 ms | 26.9 ms | 135 µs | 16 µs | 27 MB | yes |
| mixed-1000 | blood | 28.6 ms | 28.4 ms | 106 µs | 9 µs | 24 MB | yes |
| mixed-5000 | rust | 346 ms | 452 ms | 1.5 ms | 91 µs | 731 MB | yes |
| mixed-5000 | rust-tuned | 182 ms | 225 ms | 844 µs | 99 µs | 522 MB | yes |
| mixed-5000 | blood | 207 ms | 209 ms | 559 µs | 49 µs | 500 MB | yes |
| mixed-10000 | rust | 1063 ms | 1480 ms | 8.6 ms | 205 µs | 2898 MB | yes |
| mixed-10000 | rust-tuned | 515 ms | 723 ms | 4.8 ms | 198 µs | 2062 MB | yes |
| mixed-10000 | blood | 611 ms | 603 ms | 3.0 ms | 102 µs | 1998 MB | yes |
| mixed-20000 | rust | out of memory | | | | | |
| mixed-20000 | rust-tuned | out of memory | | | | | |
| mixed-20000 | blood | out of memory | | | | | |
| prose-100000 | rust | 24.3 ms | 23.8 ms | 2.8 ms | 2.4 ms | 41 MB | yes |
| prose-100000 | rust-tuned | 23.0 ms | 25.2 ms | 2.8 ms | 2.4 ms | 42 MB | yes |
| prose-100000 | blood | 20.5 ms | 19.7 ms | 2.1 ms | 1.6 ms | 41 MB | yes |
| prose-1000000 | rust | 264 ms | 255 ms | 38.2 ms | 24.8 ms | 325 MB | yes |
| prose-1000000 | rust-tuned | 256 ms | 258 ms | 29.8 ms | 25.5 ms | 325 MB | yes |
| prose-1000000 | blood | 238 ms | 253 ms | 37.0 ms | 31.4 ms | 352 MB | yes |
| sumblock-100 | rust | 1.8 ms | 1.9 ms | 1.1 ms | 1 µs | 5 MB | yes |
| sumblock-100 | rust-tuned | 578 µs | 579 µs | 124 µs | 1 µs | 6 MB | yes |
| sumblock-100 | blood | 427 µs | 418 µs | 79 µs | 0 µs | 6 MB | yes |
| sumblock-1000 | rust | 109 ms | 111 ms | 99.0 ms | 15 µs | 20 MB | yes |
| sumblock-1000 | rust-tuned | 7.1 ms | 8.0 ms | 1.3 ms | 15 µs | 20 MB | yes |
| sumblock-1000 | blood | 5.6 ms | 5.6 ms | 806 µs | 8 µs | 14 MB | yes |
| sumblock-2000 | rust | 430 ms | 434 ms | 397 ms | 31 µs | 62 MB | yes |
| sumblock-2000 | rust-tuned | 17.9 ms | 21.9 ms | 2.6 ms | 31 µs | 59 MB | yes |
| sumblock-2000 | blood | 14.7 ms | 15.3 ms | 1.6 ms | 16 µs | 46 MB | yes |
| sumblock-5000 | rust | 2645 ms | 2625 ms | 2527 ms | 88 µs | 352 MB | yes |
| sumblock-5000 | rust-tuned | 69.7 ms | 90.2 ms | 6.9 ms | 87 µs | 328 MB | yes |
| sumblock-5000 | blood | 62.3 ms | 61.5 ms | 4.2 ms | 53 µs | 265 MB | yes |
| sumblock-20000 | rust | stack overflow | | | | | |
| sumblock-20000 | rust-tuned | stack overflow | | | | | |
| sumblock-20000 | blood | 715 ms | 750 ms | 19.6 ms | 175 µs | 4130 MB | yes |
| units-1000 | rust | 119 ms | 143 ms | 1.2 ms | 16 µs | 124 MB | yes |
| units-1000 | rust-tuned | 38.1 ms | 47.3 ms | 587 µs | 16 µs | 92 MB | yes |
| units-1000 | blood | 33.8 ms | 33.2 ms | 411 µs | 7 µs | 95 MB | yes |
| units-5000 | rust | 4489 ms | 5196 ms | 16.2 ms | 98 µs | 5373 MB | yes |
| units-5000 | rust-tuned | 1364 ms | 1945 ms | 12.6 ms | 155 µs | 4604 MB | yes |
| units-5000 | blood | 1790 ms | 1807 ms | 12.4 ms | 51 µs | 5265 MB | yes |

## What the port does differently from fend-core

- An expression's remaining input is not parsed again after every term. That made long sums
  quadratic; it is most of the `sumblock` difference.
- GCDs of machine-word numbers run on machine words, and a large number is first reduced modulo a
  small one.
- Small products and sums don't allocate, powers skip a final unused squaring, comparing fractions
  doesn't look for a common denominator first.
- Digits of a literal are read as an integer, not as full numbers with units.
- A unit's base units are a short list, not a hash map.
- Long chains of operators are evaluated with a loop, so they need no stack.

The checkpoint design is the same in all three: a copy of every variable each 16 lines. That is why
memory grows with the square of the number of lines and why sheets of about 20,000 calculating lines
run out.

## Executables (bytes, stripped)

| | Rust | Blood |
|---|--:|--:|
| CLI | 3,531,136 | 1,676,592 |
| Desktop app | 41,697,400 | 3,511,952 + 9,330,952 (`libwgpu_native.so`) |

The Rust app links its renderer in; the Blood app needs wgpu-native beside it and uses the system's
HarfBuzz, FreeType and Fontconfig.

## Desktop app

Time until the window appears, and memory two seconds later.

| Pad | Rust | Blood |
|---|--:|--:|
| 12 lines | 151 ms, 87 MB | 101 ms, 90 MB |
| `mixed-5000` | 907 ms, 818 MB | 515 ms, 587 MB |
| `prose-100000` | 235 ms, 136 MB | 116 ms, 126 MB |

## Where results differ

On 76,000 random expressions the port and fend-core differ in 193. About 150 of those are expressions
one side doesn't finish within the 0.3 s limit, or that hang fend-core. The others, and more found by hand:

- The last digits of some trigonometric results, from a different math library.
- `i^-1` panics in fend-core, which ends the Rust app; the port answers `-i`.
- fend-core drops the character after a superscript, so `3²+4` fails; the port answers 13.
- Endless recursion (`f = x: f(x)`) and thousands of nested parentheses overflow the stack in the
  Rust version; the port reports an error.
- fend-core rounds tiny inexact numbers up to 1: `(2/3)/10^10` shows `1`. The port still does the same.
