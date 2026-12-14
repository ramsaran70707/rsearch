# The Inverted Index
An inverted index maps every term to the list of documents that contain it, called a postings list. Storing term positions in the postings makes phrase queries possible. Postings are usually compressed with delta encoding and variable-length integers, because the gaps between sorted document ids are small numbers.
