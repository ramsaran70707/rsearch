# Distributed Consensus with Raft
Raft is a consensus algorithm that keeps a replicated log consistent across a cluster. A leader is elected by majority vote and appends entries to followers; an entry is committed once a majority has stored it. If the leader crashes, a new election begins after a randomized timeout.
