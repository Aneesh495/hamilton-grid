# Exact finite domino tiling study

This is a standalone abstract combinatorial study, not Hamilton Grid's
simulation, arena, navigation, or routing system. Inputs are rectangular
mathematical boards with blocked cells.

Width is 1 through 10, height is 0 through 20. The board input is width,
height, and one unsigned decimal row mask per row. Bit i denotes a blocked
cell in column i. A tiling consists of nonoverlapping adjacent-cell
dominoes covering every unblocked cell exactly. The empty board has one
tiling. Counts and zero-based canonical ranks use checked u128 arithmetic.

The row-frontier producer enumerates local row profiles. Canonical unrank
skips entire subtrees using exact suffix counts. At the lowest available
cell the horizontal choice precedes the vertical choice. Rank accepts
reordered or reoriented tiles after independent complete coverage checking.
The detached verifier instead scans one cell at a time using a shifted
occupancy mask, checks count and rank, and returns explicit UNKNOWN when
the configured state budget cannot finish. A positive count is only
accepted after actual independent replay.

Node or Cargo are not needed for the isolated mathematical CLI, only a Rust compiler:

```sh
rustc --edition=2021 -O studies/domino/main.rs -o /tmp/domino-study
printf '4 3\n0\n0\n0\n' > /tmp/domino-board.txt
/tmp/domino-study count < /tmp/domino-board.txt
/tmp/domino-study rank 10 < /tmp/domino-board.txt > /tmp/domino-proof.txt
/tmp/domino-study verify /tmp/domino-proof.txt 100000 < /tmp/domino-board.txt
```

A 4x3 rectangle has exactly 11 tilings; the hard 10x20 empty rectangle
has 289415868852204573601981. Native tests compare every 4x3 blocked mask,
cover all 823 known literal tilings in canonical order, and test the hard
rectangle at first, middle and last ranks. The hard count also matches an
independent exact signed bipartite determinant and cell-wise replay model.
No empirical or operational conclusions follow from these finite facts.

## Reproducible isolated package

```sh
python3 studies/domino/package.py /tmp/domino-source.tar
mkdir -p /tmp/domino-source
tar -xf /tmp/domino-source.tar -C /tmp/domino-source
cd /tmp/domino-source
python3 studies/domino/acceptance.py
```

The archive contains exactly five study source/documentation/packaging files,
with fixed tar metadata and deterministic order. Acceptance compares two
builds plus a relocated rebuild, checks all file bytes, compiles the actual
native CLI and independent replay tests, and verifies a detached rank
certificate from outside the source directory. No datasets, generated
binaries or simulation engine are included.

## Exact edge support

```sh
/tmp/domino-study support < /tmp/domino-board.txt
```

A support count is the number of complete tilings containing a given unit
domino. Output lists every locally admissible edge in canonical coordinate
order (first row, first column, second row, second column, count), including
edges that cannot occur. When the total is positive, a count equal to the
total means forced; zero means impossible. The implementation combines
forward row counts and memoized suffix counts at each local transition,
without enumerating complete tilings. Independent literal covers across all
4096 masks account for 2911 tile incidences; the hard-board check confirms
every cell's incident support sums to the total and symmetry is preserved.
The detached certificate command verifies total and rank, not the support
report itself.
