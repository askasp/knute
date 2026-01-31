use regex::Regex;
use std::sync::LazyLock;
use uuid::Uuid;

use crate::infra::event_log::EventEnvelope;
use crate::infra::{DbResult, SharedDb, WriteBatch, CF_IDX, CF_RM};
use crate::projections::Projector;

use super::super::events::{NodeEvent, STREAM_KIND_NODE};
use super::super::views::NodeView;

/// Regex to extract [[wiki-style]] links from body text
static LINK_REGEX: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\[\[([^\]]+)\]\]").expect("Invalid regex"));

/// Key for outgoing links: idx/link_from/{from_id}/{to_id}
fn link_from_key(from_id: &Uuid, to_id: &Uuid) -> String {
    format!("idx/link_from/{}/{}", from_id, to_id)
}

/// Key for backlinks: idx/link_to/{to_id}/{from_id}
fn link_to_key(to_id: &Uuid, from_id: &Uuid) -> String {
    format!("idx/link_to/{}/{}", to_id, from_id)
}

/// Extract UUIDs from [[uuid]] style links in text
fn extract_links(body: &str) -> Vec<Uuid> {
    LINK_REGEX
        .captures_iter(body)
        .filter_map(|cap| cap.get(1))
        .filter_map(|m| Uuid::parse_str(m.as_str()).ok())
        .collect()
}

pub struct LinkGraphProjector {
    db: SharedDb,
}

impl LinkGraphProjector {
    pub fn new(db: SharedDb) -> Self {
        Self { db }
    }
}

impl Projector for LinkGraphProjector {
    fn name(&self) -> &'static str {
        "link_graph"
    }

    fn version(&self) -> u32 {
        1
    }

    fn handle(&self, event: &EventEnvelope, batch: &mut WriteBatch) -> DbResult<()> {
        // Only handle node stream events
        if event.stream_key.kind != STREAM_KIND_NODE {
            return Ok(());
        }

        let node_event: NodeEvent = match event.payload_as() {
            Ok(e) => e,
            Err(_) => return Ok(()),
        };

        match node_event {
            NodeEvent::Created(e) => {
                // Extract and index links from body
                let links = extract_links(&e.body);
                for to_id in links {
                    batch.put(CF_IDX, &link_from_key(&e.id, &to_id), Vec::new());
                    batch.put(CF_IDX, &link_to_key(&to_id, &e.id), Vec::new());
                }
            }

            NodeEvent::Updated(e) => {
                let key = format!("rm/node/{}", e.id);
                if let Some(view) = self.db.get_json::<NodeView>(CF_RM, &key)? {
                    // Remove old links
                    let old_links = extract_links(&view.body);
                    for to_id in old_links {
                        batch.delete(CF_IDX, &link_from_key(&e.id, &to_id));
                        batch.delete(CF_IDX, &link_to_key(&to_id, &e.id));
                    }

                    // Add new links
                    let new_links = extract_links(&e.body);
                    for to_id in new_links {
                        batch.put(CF_IDX, &link_from_key(&e.id, &to_id), Vec::new());
                        batch.put(CF_IDX, &link_to_key(&to_id, &e.id), Vec::new());
                    }
                }
            }

            NodeEvent::Deleted(e) => {
                let key = format!("rm/node/{}", e.id);
                if let Some(view) = self.db.get_json::<NodeView>(CF_RM, &key)? {
                    // Remove all outgoing links
                    let links = extract_links(&view.body);
                    for to_id in links {
                        batch.delete(CF_IDX, &link_from_key(&e.id, &to_id));
                        batch.delete(CF_IDX, &link_to_key(&to_id, &e.id));
                    }
                }
            }

            _ => {}
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_extract_links() {
        let body = "Check out [[550e8400-e29b-41d4-a716-446655440000]] and [[6ba7b810-9dad-11d1-80b4-00c04fd430c8]]";
        let links = extract_links(body);
        assert_eq!(links.len(), 2);
        assert_eq!(
            links[0],
            Uuid::parse_str("550e8400-e29b-41d4-a716-446655440000").unwrap()
        );
        assert_eq!(
            links[1],
            Uuid::parse_str("6ba7b810-9dad-11d1-80b4-00c04fd430c8").unwrap()
        );
    }

    #[test]
    fn test_extract_links_no_matches() {
        let body = "No links here";
        let links = extract_links(body);
        assert!(links.is_empty());
    }

    #[test]
    fn test_extract_links_invalid_uuid() {
        let body = "Invalid [[not-a-uuid]] link";
        let links = extract_links(body);
        assert!(links.is_empty());
    }
}
