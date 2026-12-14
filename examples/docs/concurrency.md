# Fearless Concurrency
Writing concurrent programs is hard because threads that share mutable state can race. Rust's type system marks which types can be sent or shared between threads, so many data races become compile errors. Channels, mutexes and atomic types cover the common patterns of message passing and shared memory.
