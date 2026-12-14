# TCP Congestion Control
TCP adjusts its sending rate to avoid overwhelming the network. Slow start grows the congestion window exponentially until loss occurs, after which congestion avoidance grows it linearly. Modern algorithms such as CUBIC and BBR model available bandwidth and round-trip time to keep throughput high and queues short.
