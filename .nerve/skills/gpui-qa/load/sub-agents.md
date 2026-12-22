Build a new folder `perf-load/` in this project. Create everything inside it and change nothing outside it. Use only the Python standard library.

Split the work across three sub-agents that run in parallel, one per package:

1. `perf-load/textkit`: a tokenizer, word-frequency counting, and a Markdown table renderer.
2. `perf-load/geo`: 2D vector and 3x3 matrix operations, polygon area, and a convex hull.
3. `perf-load/scheduler`: a priority queue, interval merging, and a parser for 5-field cron expressions that lists the next N run times.

Tell each sub-agent to:

- write its package as several small modules, one file per tool call, each with `unittest` tests in `tests/`;
- run its tests after every new file with `python3 -m unittest discover -v` and fix failures before moving on;
- aim for at least 40 tests;
- finish with a `README.md` that lists the modules and the test count.

While the sub-agents work, start two background commands yourself and keep them running:

- `for i in $(seq 36); do python3 -m unittest discover -s perf-load -t . -v 2>&1 | tail -n 3; sleep 5; done`
- `for i in $(seq 180); do echo "tick $i: $(find perf-load -name '*.py' | wc -l) files"; sleep 1; done`

When every sub-agent has finished, read each README, run the whole suite once more, and report the module count and the test count per package.
