# Optimizing Hot Loops
Before optimizing, measure: a profiler shows where time is actually spent. Common optimizations include avoiding allocation inside hot loops, improving cache locality by storing data contiguously, and choosing better algorithms. An optimal algorithm with poor memory access patterns can still lose to a simpler one that stays in cache.
