use std::fs;
use std::path::Path;
use std::sync::{Arc, Mutex};

use serde::Serialize;
use tantivy::collector::TopDocs;
use tantivy::query::{BooleanQuery, Occur, Query, QueryParser, RegexQuery};
use tantivy::schema::{Field, NumericOptions, STORED, STRING, Schema, TEXT, Value};
use tantivy::{Index, IndexReader, IndexWriter, ReloadPolicy, TantivyDocument, Term, doc};

#[derive(Debug, Clone, Serialize)]
pub struct SearchHit {
    pub node_id: String,
    pub path: String,
    pub name: String,
    pub content_type: String,
    pub size: u64,
    pub score: f32,
}

#[derive(Debug, Clone, Serialize)]
pub struct SearchResponse {
    pub query: String,
    pub total: usize,
    pub hits: Vec<SearchHit>,
}

#[derive(Clone)]
pub struct SearchIndex {
    index: Index,
    reader: IndexReader,
    writer: Arc<Mutex<IndexWriter>>,
    f_node_id: Field,
    f_path: Field,
    f_name: Field,
    f_content_type: Field,
    f_size: Field,
    f_body: Field,
}

impl SearchIndex {
    pub fn open(dir: &Path) -> tantivy::Result<Self> {
        fs::create_dir_all(dir)?;

        let mut schema_builder = Schema::builder();
        let f_node_id = schema_builder.add_text_field("node_id", STRING | STORED);
        let f_path = schema_builder.add_text_field("path", TEXT | STORED);
        let f_name = schema_builder.add_text_field("name", TEXT | STORED);
        let f_content_type = schema_builder.add_text_field("content_type", STRING | STORED);
        let f_size = schema_builder.add_u64_field("size", NumericOptions::default().set_stored());
        let f_body = schema_builder.add_text_field("body", TEXT);
        let schema = schema_builder.build();

        let index = if dir.join("meta.json").exists() {
            Index::open_in_dir(dir)?
        } else {
            Index::create_in_dir(dir, schema)?
        };

        let reader = index
            .reader_builder()
            .reload_policy(ReloadPolicy::Manual)
            .try_into()?;
        let writer = index.writer(15_000_000)?;

        Ok(Self {
            index,
            reader,
            writer: Arc::new(Mutex::new(writer)),
            f_node_id,
            f_path,
            f_name,
            f_content_type,
            f_size,
            f_body,
        })
    }

    pub fn upsert(
        &self,
        node_id: &str,
        path: &str,
        content_type: &str,
        size: u64,
        body: &str,
    ) -> tantivy::Result<()> {
        let name = path.rsplit('/').next().unwrap_or(path);
        let mut writer = self.writer.lock().unwrap();
        writer.delete_term(Term::from_field_text(self.f_node_id, node_id));
        writer.add_document(doc!(
            self.f_node_id => node_id,
            self.f_path => path,
            self.f_name => name,
            self.f_content_type => content_type,
            self.f_size => size,
            self.f_body => body,
        ))?;
        writer.commit()?;
        self.reader.reload()?;
        Ok(())
    }

    pub fn delete(&self, node_id: &str) -> tantivy::Result<()> {
        let mut writer = self.writer.lock().unwrap();
        writer.delete_term(Term::from_field_text(self.f_node_id, node_id));
        writer.commit()?;
        self.reader.reload()?;
        Ok(())
    }

    pub fn search(&self, query_str: &str, limit: usize) -> tantivy::Result<SearchResponse> {
        let trimmed = query_str.trim();
        if trimmed.is_empty() {
            return Ok(SearchResponse {
                query: String::new(),
                total: 0,
                hits: Vec::new(),
            });
        }

        let searcher = self.reader.searcher();
        let parser = QueryParser::for_index(&self.index, vec![self.f_name, self.f_path, self.f_body]);
        let parsed = parser.parse_query(trimmed)?;

        let mut clauses: Vec<(Occur, Box<dyn Query>)> = vec![(Occur::Should, parsed)];
        let lower = trimmed.to_ascii_lowercase();
        if !lower.contains(' ') && !lower.contains(':') && !lower.contains('"') {
            let escaped = escape_regex(&lower);
            let pat = format!(".*{escaped}.*");
            if let Ok(rq_name) = RegexQuery::from_pattern(&pat, self.f_name) {
                clauses.push((Occur::Should, Box::new(rq_name)));
            }
            if let Ok(rq_path) = RegexQuery::from_pattern(&pat, self.f_path) {
                clauses.push((Occur::Should, Box::new(rq_path)));
            }
        }
        let query = BooleanQuery::new(clauses);
        let top_docs = searcher.search(&query, &TopDocs::with_limit(limit))?;

        let mut hits = Vec::with_capacity(top_docs.len());
        for (score, doc_addr) in top_docs {
            let doc: TantivyDocument = searcher.doc(doc_addr)?;
            let node_id = doc
                .get_first(self.f_node_id)
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_string();
            let path = doc
                .get_first(self.f_path)
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_string();
            let name = doc
                .get_first(self.f_name)
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_string();
            let content_type = doc
                .get_first(self.f_content_type)
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_string();
            let size = doc
                .get_first(self.f_size)
                .and_then(|v| v.as_u64())
                .unwrap_or(0);

            hits.push(SearchHit {
                node_id,
                path,
                name,
                content_type,
                size,
                score,
            });
        }

        Ok(SearchResponse {
            query: trimmed.to_string(),
            total: hits.len(),
            hits,
        })
    }
}

fn escape_regex(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for c in raw.chars() {
        if "\\.+*?()|[]{}^$".contains(c) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}
