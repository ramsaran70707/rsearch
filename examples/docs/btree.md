# B-Trees in Databases
Most relational databases store tables and indexes in B-trees. Each node holds many keys, so the tree stays shallow and a lookup touches only a few disk pages. Range scans walk the leaves in order. Write-ahead logging keeps B-tree updates durable when the database crashes in the middle of a write.
