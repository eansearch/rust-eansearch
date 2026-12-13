#![allow(dead_code)]

//! # EANSearch
//!
//! A library to search the EAN barcode database at [EAN-Search.org](https://www.ean-search.org)
//!
//! (c) 2025-2026 Relaxed Communications GmbH <info@relaxedcommunications.com>
//!
//! To use the library, you need an API token, see [https://www.ean-search.org/ean-database-api.html](https://www.ean-search.org/ean-database-api.html)
//!
//! The [API introduction](https://www.ean-search.org/ean-api-intro.html) describes all operations,
//! with examples in other languages. Libraries for other programming languages are listed on the
//! [EAN-Search libraries page](https://www.ean-search.org/ean-libraries.html).

use std::{fmt, thread, time};
use std::error::Error;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_with::{DisplayFromStr, serde_as};
use serde_json::Value;
use base64::{Engine as _, alphabet, engine::{general_purpose, DecodePaddingMode}};

/// A product returned from the EAN database
#[serde_as]
#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Product {
    #[serde_as(as = "DisplayFromStr")]
    pub ean: u64,
    pub name: String,
    #[serde_as(as = "DisplayFromStr")]
    pub category_id: i32,
    pub category_name: String,
    pub issuing_country: String,
}

impl std::fmt::Display for Product {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "EAN {}: {} (category {}: {}) from {}", self.ean, self.name, self.category_id, self.category_name, self.issuing_country)
    }
}

/// A product returned from the EAN database (extended version)
#[serde_as]
#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ExtProduct {
    #[serde_as(as = "DisplayFromStr")]
    pub ean: u64,
    pub name: String,
    #[serde_as(as = "DisplayFromStr")]
    pub category_id: i32,
    pub category_name: String,
    #[serde_as(as = "DisplayFromStr")]
    pub google_category_id: i32,
    pub issuing_country: String,
}

impl std::fmt::Display for ExtProduct {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "EAN {}: {} (category {}: {}, google category {}) from {}", self.ean, self.name, self.category_id, self.category_name, self.google_category_id, self.issuing_country)
    }
}

#[serde_as]
#[derive(Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
struct ProductCountry {
    #[serde_as(as = "DisplayFromStr")]
    ean: u64,
    issuing_country: String,
}

#[serde_as]
#[derive(Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
struct AsinLookup {
    #[serde_as(as = "DisplayFromStr")]
    ean: u64,
    asin: String,
}

#[serde_as]
#[derive(Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
struct LccnLookup {
    #[serde_as(as = "DisplayFromStr")]
    ean: u64,
    lccn: String,
}

#[serde_as]
#[derive(Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
struct VerifyChecksum {
    #[serde_as(as = "DisplayFromStr")]
    ean: u64,
    valid: String,
}

#[serde_as]
#[derive(Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
struct BarcodeImage {
    #[serde_as(as = "DisplayFromStr")]
    ean: u64,
    barcode: String,
}

#[serde_as]
#[derive(Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
struct AccountStatus {
    id: String,
    requests: u32,
    requestlimit: u32,
}

#[serde_as]
#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
struct APIError {
    error: String,
}

const MAX_API_TRIES: i32 = 3;
const API_URL: &str = "https://api.ean-search.org/api";

/// The access object to make API requests to the EAN database
pub struct EANSearch {
    client: reqwest::blocking::Client,
    token: String,
    remaining: i64,
}

impl EANSearch {
    /// Construct the database access object with your API token
    pub fn new(token: &str) -> Self {
        let client = reqwest::blocking::Client::builder()
            .user_agent(concat!("rust-eansearch/", env!("CARGO_PKG_VERSION")))
            .build().expect("failed to initialize HTTP client");
        let token = String::from(token);
        let remaining = -1;
        Self { client, token, remaining }
    }

    /// Search for a product by EAN barcode
    pub fn barcode_lookup(&mut self, ean: u64, language: Option<i8>) -> Result<Option<ExtProduct>, Box<dyn Error>> {
        self.api_call_first::<ExtProduct>(&[
            ("op", "barcode-lookup".to_string()),
            ("ean", ean.to_string()),
            ("language", language.unwrap_or(1).to_string()),
        ])
    }

    /// Lookup a book by ISBN-10 or ISBN-13 code
    pub fn isbn_lookup(&mut self, isbn: u64) -> Result<Option<ExtProduct>, Box<dyn Error>> {
        self.api_call_first::<ExtProduct>(&[
            ("op", "barcode-lookup".to_string()),
            ("isbn", isbn.to_string()),
        ])
    }

    /// Make an API request, retrying a few times if we hit the rate limit
    fn api_call(&mut self, params: &[(&str, String)]) -> Result<String, Box<dyn Error>> {
        let mut query: Vec<(&str, &str)> = vec![("format", "json"), ("token", self.token.as_str())];
        query.extend(params.iter().map(|(k, v)| (*k, v.as_str())));
        let url = reqwest::Url::parse_with_params(API_URL, &query)?;
        let mut tries = 1;
        loop {
            let resp = self.client.get(url.clone()).send()?;
            self.remaining = resp.headers().get("x-credits-remaining")
                .and_then(|v| v.to_str().ok())
                .and_then(|v| v.parse().ok())
                .unwrap_or(-1);
            if resp.status() == reqwest::StatusCode::TOO_MANY_REQUESTS && tries < MAX_API_TRIES {
                thread::sleep(time::Duration::from_secs(1)); // wait 1 sec
                tries += 1;
                continue;
            }
            return Ok(resp.text()?);
        }
    }

    /// Parse an API error message from the response body
    fn api_error(body: &str) -> Option<String> {
        serde_json::from_str::<Vec<APIError>>(body).ok()
            .and_then(|mut e| if e.is_empty() { None } else { Some(e.swap_remove(0).error) })
    }

    /// Call the API and return the first entry of the result list (None if nothing was found)
    fn api_call_first<T: DeserializeOwned>(&mut self, params: &[(&str, String)]) -> Result<Option<T>, Box<dyn Error>> {
        let body = self.api_call(params)?;
        match serde_json::from_str::<Vec<T>>(&body) {
            Ok(mut l) => Ok(if l.is_empty() { None } else { Some(l.swap_remove(0)) }),
            Err(_e) => match Self::api_error(&body) {
                Some(e) if e.to_lowercase().contains("not found") => Ok(None), // no match is not an error
                Some(e) => Err(e.into()), // API error
                None => Err("Undefined API error".into()),
            },
        }
    }

    /// Call the API and return the first entry of the result list, a missing result is an error
    fn api_call_single<T: DeserializeOwned>(&mut self, params: &[(&str, String)]) -> Result<T, Box<dyn Error>> {
        let body = self.api_call(params)?;
        match serde_json::from_str::<Vec<T>>(&body) {
            Ok(mut l) if !l.is_empty() => Ok(l.swap_remove(0)),
            _ => Err(Self::api_error(&body).unwrap_or_else(|| "Undefined API error".to_string()).into()),
        }
    }

    fn api_call_list(&mut self, params: &[(&str, String)]) -> Result<Vec<Product>, Box<dyn Error>> {
        let body = self.api_call(params)?;
        if let Some(e) = Self::api_error(&body) {
            return Err(e.into()); // API error
        }
        let mut json : Value = serde_json::from_str(&body)?;
        let result : Vec<Product> = serde_json::from_value(json["productlist"].take())?;
        Ok(result)
    }

    /// Find the Amazon ASIN for an EAN / ISBN-13 barcode
    pub fn find_asin_for_ean(&mut self, ean: u64) -> Result<Option<String>, Box<dyn Error>> {
        Ok(self.api_call_first::<AsinLookup>(&[
            ("op", "asin-for-ean-lookup".to_string()),
            ("ean", ean.to_string()),
        ])?.map(|r| r.asin))
    }

    /// Find the EAN barcode for an Amazon ASIN
    pub fn find_ean_for_asin(&mut self, asin: &str) -> Result<Option<u64>, Box<dyn Error>> {
        Ok(self.api_call_first::<AsinLookup>(&[
            ("op", "ean-for-asin-lookup".to_string()),
            ("asin", asin.to_string()),
        ])?.map(|r| r.ean))
    }

    /// Find the Library of Congress Control Number (LCCN) for an EAN / ISBN-13 barcode
    pub fn find_lccn_for_ean(&mut self, ean: u64) -> Result<Option<String>, Box<dyn Error>> {
        Ok(self.api_call_first::<LccnLookup>(&[
            ("op", "lccn-for-ean-lookup".to_string()),
            ("ean", ean.to_string()),
        ])?.map(|r| r.lccn))
    }

    /// Find the EAN barcode for a Library of Congress Control Number (LCCN).
    /// Note that there can be multiple EANs for one LCCN, this returns the first one found.
    pub fn find_ean_for_lccn(&mut self, lccn: &str) -> Result<Option<u64>, Box<dyn Error>> {
        Ok(self.api_call_first::<LccnLookup>(&[
            ("op", "ean-for-lccn-lookup".to_string()),
            ("lccn", lccn.to_string()),
        ])?.map(|r| r.ean))
    }

    /// Search for all products with an EAN barcode starting with this prefix
    pub fn barcode_prefix_search(&mut self, prefix: u64, language: Option<i8>, page: Option<i32>) -> Result<Vec<Product>, Box<dyn Error>> {
        self.api_call_list(&[
            ("op", "barcode-prefix-search".to_string()),
            ("prefix", prefix.to_string()),
            ("page", page.unwrap_or(0).to_string()),
            ("language", language.unwrap_or(1).to_string()),
        ])
    }

    /// Search for all products matching all keywords in name parameter
    pub fn product_search(&mut self, name: &str, language: Option<i8>, page: Option<i32>) -> Result<Vec<Product>, Box<dyn Error>> {
        self.api_call_list(&[
            ("op", "product-search".to_string()),
            ("name", name.to_string()),
            ("language", language.unwrap_or(99).to_string()),
            ("page", page.unwrap_or(0).to_string()),
        ])
    }

    /// Search for products with similar keywords: finds products that match many, but not necessarily all keywords.
    ///
    /// See [similar product search](https://www.ean-search.org/blog/api-similar-product-search.html) for details.
    pub fn similar_product_search(&mut self, name: &str, language: Option<i8>, page: Option<i32>) -> Result<Vec<Product>, Box<dyn Error>> {
        self.api_call_list(&[
            ("op", "similar-product-search".to_string()),
            ("name", name.to_string()),
            ("language", language.unwrap_or(99).to_string()),
            ("page", page.unwrap_or(0).to_string()),
        ])
    }

    /// Search for all products in a product category, optionally restricted by keywords in the name parameter
    pub fn category_search(&mut self, category: i32, name: Option<&str>, language: Option<i8>, page: Option<i32>) -> Result<Vec<Product>, Box<dyn Error>> {
        let mut params = vec![
            ("op", "category-search".to_string()),
            ("category", category.to_string()),
        ];
        if let Some(n) = name {
            params.push(("name", n.to_string()));
        }
        params.push(("language", language.unwrap_or(99).to_string()));
        params.push(("page", page.unwrap_or(0).to_string()));
        self.api_call_list(&params)
    }

    /// Query the country that issued an EAN barcode (available, even if we don't have specific information on the product)
    pub fn issuing_country(&mut self, ean: u64) -> Result<String, Box<dyn Error>> {
        Ok(self.api_call_single::<ProductCountry>(&[
            ("op", "issuing-country".to_string()),
            ("ean", ean.to_string()),
        ])?.issuing_country)
    }

    /// Verify if the provided number is a valid EAN barcode
    pub fn verify_checksum(&mut self, ean: u64) -> Result<bool, Box<dyn Error>> {
        Ok(self.api_call_single::<VerifyChecksum>(&[
            ("op", "verify-checksum".to_string()),
            ("ean", ean.to_string()),
        ])?.valid == "1")
    }

    /// Get a PNG image of the EAN barcode
    pub fn barcode_image(&mut self, ean: u64, width: Option<i32>, height: Option<i32>) -> Result<Vec<u8>, Box<dyn Error>> {
        let img = self.api_call_single::<BarcodeImage>(&[
            ("op", "barcode-image".to_string()),
            ("ean", ean.to_string()),
            ("width", width.unwrap_or(102).to_string()),
            ("height", height.unwrap_or(50).to_string()),
        ])?;
        // accept base64 data with or without padding
        let engine = general_purpose::GeneralPurpose::new(&alphabet::STANDARD,
            general_purpose::GeneralPurposeConfig::new().with_decode_padding_mode(DecodePaddingMode::Indifferent));
        Ok(engine.decode(&img.barcode)?)
    }

    /// Check how many requests are still available for your account in this payment cycle
    /// (returns -1 if the number of remaining credits could not be determined)
    pub fn credits_remaining(&mut self) -> i64 {
        if self.remaining < 0 {
            let _ = self.api_call(&[("op", "account-status".to_string())]);
        }
        self.remaining
    }

}

#[cfg(test)]
mod tests {
    use super::*;
    use std::env;

    #[test]
    fn test_barcode_lookup() {
        let token = env::var("EAN_SEARCH_API_TOKEN").expect("EAN_SEARCH_API_TOKEN not set");
        let mut eansearch = EANSearch::new(&token);
        let product = eansearch.barcode_lookup(5099750442227, Some(1));
        assert!(product.is_ok()); // check if API call went through ok
        let product = product.unwrap(); // extract from Result
        assert!(product.is_some()); // check if a product was found
        let product = product.unwrap();
        assert!(product.name.contains("Thriller"));
        assert_eq!(product.category_id, 45);
        assert_eq!(product.category_name, "Music");
        assert_eq!(product.google_category_id, 855);
        assert_eq!(product.issuing_country, "UK");
    }

    #[test]
    fn test_barcode_lookup_invalid() {
        let token = env::var("EAN_SEARCH_API_TOKEN").expect("EAN_SEARCH_API_TOKEN not set");
        let mut eansearch = EANSearch::new(&token);
        let product = eansearch.barcode_lookup(1, None);
        assert!(product.is_err());
    }

    #[test]
    fn test_barcode_lookup_not_found() {
        let token = env::var("EAN_SEARCH_API_TOKEN").expect("EAN_SEARCH_API_TOKEN not set");
        let mut eansearch = EANSearch::new(&token);
		//let credits_before = eansearch.credits_remaining();
        let product = eansearch.barcode_lookup(4603300350552, None);
        if product.is_err() {
            println!("Error = {:?}", product.as_ref().err())
        }
		//let credits_after = eansearch.credits_remaining();
        assert!(product.is_ok());
        assert!(!product.unwrap().is_some());
        //assert!(credits_before > credits_after);
    }

    #[test]
    fn test_barcode_lookup_api_error() {
        let mut eansearch = EANSearch::new("xxx"); // invalid token
        let product = eansearch.barcode_lookup(5099750442227, None);
        if product.is_err() {
            println!("Error = {:?}", product.as_ref().err())
        }
        assert!(product.is_err());
        let msg = format!("{:?}", product.as_ref().err());
        assert!(msg == "Some(\"Invalid token\")");
    }

    #[test]
    fn test_isbn_lookup() {
        let token = env::var("EAN_SEARCH_API_TOKEN").expect("EAN_SEARCH_API_TOKEN not set");
        let mut eansearch = EANSearch::new(&token);
        let product = eansearch.isbn_lookup(1119578884);
        assert!(product.is_ok()); // check if API call went through ok
        let product = product.unwrap(); // extract from Result
        assert!(product.is_some()); // check if a product was found
        let product = product.unwrap();
        assert!(product.name.contains("Linux"));
        assert_eq!(product.category_id, 15);
        assert_eq!(product.category_name, "Books and Magazines");
        assert_eq!(product.google_category_id, 784);
    }

    #[test]
    fn test_find_asin_for_ean() {
        let token = env::var("EAN_SEARCH_API_TOKEN").expect("EAN_SEARCH_API_TOKEN not set");
        let mut eansearch = EANSearch::new(&token);
        let asin = eansearch.find_asin_for_ean(9781119578888);
        assert!(asin.is_ok());
        if let Some(a) = asin.unwrap() {
            assert_eq!(a.len(), 10); // ASINs are always 10 characters
            let ean = eansearch.find_ean_for_asin(&a);
            assert!(ean.is_ok());
            assert!(ean.unwrap().is_some());
        }
    }

    #[test]
    fn test_find_asin_for_ean_not_found() {
        let token = env::var("EAN_SEARCH_API_TOKEN").expect("EAN_SEARCH_API_TOKEN not set");
        let mut eansearch = EANSearch::new(&token);
        let asin = eansearch.find_asin_for_ean(4603300350552);
        assert!(asin.is_ok());
        assert!(asin.unwrap().is_none());
    }

    #[test]
    fn test_find_ean_for_asin_api_error() {
        let mut eansearch = EANSearch::new("xxx"); // invalid token
        let ean = eansearch.find_ean_for_asin("B000000000");
        assert!(ean.is_err());
        let msg = format!("{:?}", ean.as_ref().err());
        assert!(msg == "Some(\"Invalid token\")");
    }

    #[test]
    fn test_find_lccn_for_ean() {
        let token = env::var("EAN_SEARCH_API_TOKEN").expect("EAN_SEARCH_API_TOKEN not set");
        let mut eansearch = EANSearch::new(&token);
        let lccn = eansearch.find_lccn_for_ean(9781119578888);
        assert!(lccn.is_ok());
        if let Some(l) = lccn.unwrap() {
            let ean = eansearch.find_ean_for_lccn(&l);
            assert!(ean.is_ok());
            assert!(ean.unwrap().is_some());
        }
    }

    #[test]
    fn test_find_ean_for_lccn_api_error() {
        let mut eansearch = EANSearch::new("xxx"); // invalid token
        let ean = eansearch.find_ean_for_lccn("2019000000");
        assert!(ean.is_err());
        let msg = format!("{:?}", ean.as_ref().err());
        assert!(msg == "Some(\"Invalid token\")");
    }

    #[test]
    fn test_barcode_prefix_search() {
        let token = env::var("EAN_SEARCH_API_TOKEN").expect("EAN_SEARCH_API_TOKEN not set");
        let mut eansearch = EANSearch::new(&token);
		//let credits_before = eansearch.credits_remaining();
        let product_list = eansearch.barcode_prefix_search(509975044, Some(1), None);
        assert!(product_list.is_ok());
        assert!(!product_list.as_ref().unwrap().is_empty());
        for p in &product_list.unwrap() {
            println!("Result: {:0>13} = {} ({})", p.ean, p.name, p.category_id);
        }
		//let credits_after = eansearch.credits_remaining();
        //assert!(credits_before > credits_after);
    }

    #[test]
    fn test_barcode_prefix_search_too_short() {
        let token = env::var("EAN_SEARCH_API_TOKEN").expect("EAN_SEARCH_API_TOKEN not set");
        let mut eansearch = EANSearch::new(&token);
        let product_list = eansearch.barcode_prefix_search(5, Some(1), None);
        if product_list.is_err() {
            println!("Error = {:?}", product_list.as_ref().err())
        }
        assert!(product_list.is_err());
    }

    #[test]
    fn test_product_search() {
        let token = env::var("EAN_SEARCH_API_TOKEN").expect("EAN_SEARCH_API_TOKEN not set");
        let mut eansearch = EANSearch::new(&token);
        let product_list = eansearch.product_search("bananaboat", Some(1), None);
        assert!(product_list.is_ok());
        assert!(!product_list.as_ref().unwrap().is_empty());
        for p in &product_list.unwrap() {
            println!("Result: {:0>13} = {} ({})", p.ean, p.name, p.category_id);
        }
    }

    #[test]
    fn test_product_search_not_found() {
        let token = env::var("EAN_SEARCH_API_TOKEN").expect("EAN_SEARCH_API_TOKEN not set");
        let mut eansearch = EANSearch::new(&token);
        let product_list = eansearch.product_search("WordNever2BFound", Some(1), None);
        assert!(product_list.is_ok());
        assert!(product_list.as_ref().unwrap().is_empty());
    }

    #[test]
    fn test_similar_product_search_found() {
        let token = env::var("EAN_SEARCH_API_TOKEN").expect("EAN_SEARCH_API_TOKEN not set");
        let mut eansearch = EANSearch::new(&token);
        let product_list = eansearch.similar_product_search("bananaboat WordNever2BFound", Some(1), None);
        assert!(product_list.is_ok());
        assert!(!product_list.as_ref().unwrap().is_empty());
        for p in &product_list.unwrap() {
            println!("Result: {:0>13} = {} ({})", p.ean, p.name, p.category_id);
        }
    }

    #[test]
    fn test_product_search_api_error() {
        let mut eansearch = EANSearch::new("xxx"); // invalid token
        let product_list = eansearch.product_search("bananaboat", Some(1), None);
        if product_list.is_err() {
            println!("Error = {:?}", product_list.as_ref().err())
        }
        assert!(product_list.is_err());
        let msg = format!("{:?}", product_list.as_ref().err());
        assert!(msg == "Some(\"Invalid token\")");
    }

    #[test]
    fn test_category_search() {
        let token = env::var("EAN_SEARCH_API_TOKEN").expect("EAN_SEARCH_API_TOKEN not set");
        let mut eansearch = EANSearch::new(&token);
        let product_list = eansearch.category_search(45, Some("bananaboat"), Some(1), None);
        assert!(product_list.is_ok());
        assert!(!product_list.as_ref().unwrap().is_empty());
        for p in &product_list.unwrap() {
            println!("Result: {:0>13} = {} ({})", p.ean, p.name, p.category_id);
        }
    }

    #[test]
    fn test_issuing_country() {
        let token = env::var("EAN_SEARCH_API_TOKEN").expect("EAN_SEARCH_API_TOKEN not set");
        let mut eansearch = EANSearch::new(&token);
        let country_lookup = eansearch.issuing_country(5099750442227);
        if country_lookup.is_err() {
            println!("Error = {:?}", country_lookup.as_ref().err())
        }
        assert!(country_lookup.is_ok());
        let country = country_lookup.unwrap();
        assert!(country == "UK");
    }

    #[test]
    fn test_verify_checksum() {
        let token = env::var("EAN_SEARCH_API_TOKEN").expect("EAN_SEARCH_API_TOKEN not set");
        let mut eansearch = EANSearch::new(&token);
        let checksum_ok = eansearch.verify_checksum(5099750442227);
        assert!(checksum_ok.is_ok());
        assert!(checksum_ok.unwrap() == true);
    }

    #[test]
    fn test_verify_checksum_fail() {
        let token = env::var("EAN_SEARCH_API_TOKEN").expect("EAN_SEARCH_API_TOKEN not set");
        let mut eansearch = EANSearch::new(&token);
        let checksum_ok = eansearch.verify_checksum(1);
        assert!(checksum_ok.is_ok());
        assert!(checksum_ok.unwrap() == false);
    }

    #[test]
    fn test_barcode_image() {
        let token = env::var("EAN_SEARCH_API_TOKEN").expect("EAN_SEARCH_API_TOKEN not set");
        let mut eansearch = EANSearch::new(&token);
        let img = eansearch.barcode_image(5099750442227, None, None);
        assert!(img.is_ok());
    }

}
