# EANSearch

Search for products by EAN barcode or product name / keywords

## Features

* Search by EAN code
* Lookup by ISBN code (ISBN-10 or ISBN-13)
* Lookup ASIN and LCCN numbers
* Search by name or keywords, all keywords or [similar products](https://www.ean-search.org/blog/api-similar-product-search.html) matching only some
* restrict search by product category
* get the issuing country for the barcode
* verify barcode checksum
* get PNG image for the EAN barcode

## Installation

```sh
cargo add eansearch
```

## How to use
```rust
// search by EAN barcode, product name in English
let mut eansearch = EANSearch::new(&token);
let product = eansearch.barcode_lookup(5099750442227, Some(1));
let product = product.unwrap(); // unwrap result
let product = product.unwrap();
println!("EAN {} is {} google category {}", product.ean, product.name, product.google_category_id);

// search by ISBN code
let book = eansearch.isbn_lookup(1119578884);
let book = book.unwrap(); // unwrap result
let book = book.unwrap();
println!("ISBN-13 {} is {}", book.ean, book.name);

// find all products with the keyword 'bananaboat'
let product_list = eansearch.product_search("bananaboat", Some(1), None);
for p in &product_list.unwrap() {
	println!("EAN {:0>13} is {} ({})", p.ean, p.name, p.category_name);
}

// find products matching some keywords, but maybe not all
let product_list = eansearch.similar_product_search("bananaboat WordNever2BFound", Some(1), None);
for p in &product_list.unwrap() {
	println!("EAN {:0>13} is {} ({})", p.ean, p.name, p.category_name);
}

// only find 'bananaboat' products from the 'Music' category
let product_list = eansearch.category_search(45, Some("bananaboat"), Some(1), None);

// download all EANs that start with 509975044xxx
let product_list = eansearch.barcode_prefix_search(509975044, Some(1), None);

// find the Amazon ASIN for a barcode, and the barcode for an ASIN
let asin = eansearch.find_asin_for_ean(9781119578888);
let ean = eansearch.find_ean_for_asin("1119578884");

// find the Library of Congress control number (LCCN) for a barcode, and the barcode for an LCCN
let lccn = eansearch.find_lccn_for_ean(9781119578888);
let ean = eansearch.find_ean_for_lccn("2019000000");

// find the country where a barcode was issued
let country_lookup = eansearch.issuing_country(5099750442227);

// check if this is really a valid barcode
let checksum_ok = eansearch.verify_checksum(5099750442227);

// get a PNG image of the barcode to display eg. on a website
let img = eansearch.barcode_image(5099750442227, None, None);

```

To use the library, you need an account and obtain an API token.

See [https://www.ean-search.org/ean-database-api.html](https://www.ean-search.org/ean-database-api.html)

## Documentation

All API operations, with examples in other languages: [EAN-Search API introduction](https://www.ean-search.org/ean-api-intro.html)

Also available for Python, Go, JavaScript, PHP and more: [EAN-Search API libraries](https://www.ean-search.org/ean-libraries.html)

## License

Licensed under either of the MIT license ([LICENSE-MIT](LICENSE-MIT)) or the Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE)), at your option.
