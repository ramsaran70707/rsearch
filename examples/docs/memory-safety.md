# Memory Safety Without Compromise
Memory safety bugs such as use-after-free, double free and buffer overflows cause a large share of security vulnerabilities. Languages achieve memory safety either with a garbage collector or with compile-time checks. Rust takes the second path: the borrow checker proves at compile time that references never outlive the data they point to.
