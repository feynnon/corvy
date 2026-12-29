//! What must hold for any input, tried on thousands of random ones (proptest).
//! A case that fails is made as small as it gets and printed.

use inbox::config::AgentAccess;
use inbox::contacts::{AddressBooks, ContactFilter, Contacts};
use inbox::kinds::file_name;
use inbox::query::{ChatFilter, Reader, SearchFilter};
use inbox::store::Store;
use inbox::sync::Indexer;
use proptest::collection::vec;
use proptest::prelude::*;
use serde_json::{json, Value};

const NETWORKS: [&str; 3] = ["signal", "whatsapp", "slack"];

fn store() -> (tempfile::TempDir, Store) {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(&dir.path().join("index.sqlite")).unwrap();
    (dir, store)
}

/// Letters of all kinds, with the ones that have a meaning somewhere more often.
fn text() -> impl Strategy<Value = String> {
    let special = r#"./\:"'*()^+-%_<>{}[]&$#; "#.chars().chain("\u{202e}\u{200f}\u{0}\n\t\u{feff}é字📎".chars()).collect::<Vec<_>>();
    vec(prop_oneof![proptest::sample::select(special), any::<char>(), proptest::char::range('a', 'e')], 0..60)
        .prop_map(|c| c.into_iter().collect())
}

/// Any JSON, a few levels deep.
fn anything() -> impl Strategy<Value = Value> {
    let leaf = prop_oneof![Just(Value::Null), any::<bool>().prop_map(Value::from), any::<i64>().prop_map(Value::from),
        any::<f64>().prop_map(Value::from), text().prop_map(Value::from)];
    leaf.prop_recursive(3, 12, 4, |inner| {
        prop_oneof![vec(inner.clone(), 0..4).prop_map(Value::from),
            proptest::collection::btree_map("[a-z_.]{1,8}", inner, 0..4).prop_map(|m| json!(m))]
    })
}

/// An event like those the bridges make, where any field may be anything.
fn event() -> impl Strategy<Value = Value> {
    let ty = proptest::sample::select(vec!["m.room.message", "m.sticker", "m.reaction", "m.room.redaction", "m.room.member",
        "m.room.name", "m.room.avatar", "m.bridge", "m.room.encrypted", "m.room.create", "com.beeper.room_features"]);
    let kind = proptest::sample::select(vec!["m.text", "m.image", "m.audio", "m.file", "m.location", "m.notice"]);
    let field = proptest::sample::select(vec!["type", "sender", "event_id", "origin_server_ts", "state_key", "redacts", "unsigned",
        "content/body", "content/msgtype", "content/url", "content/info", "content/filename", "content/m.relates_to",
        "content/m.new_content", "content/displayname", "content/membership", "content/protocol", "content/channel", "content/name",
        "content/reaction", "content/reaction_count", "content/allowed_reactions", "content/bridgebot"]);
    (ty, kind, 0..4u8, 0..4u8, text(), vec((field, anything()), 0..4)).prop_map(|(ty, kind, id, about, body, odd)| {
        let mut e = json!({"type": ty, "event_id": format!("${id}"), "sender": "@ada:x", "origin_server_ts": 1,
            "redacts": format!("${about}"), "content": {"msgtype": kind, "body": body, "url": "mxc://x/y", "membership": "join",
            "m.relates_to": {"rel_type": "m.replace", "key": "👍", "event_id": format!("${about}")}}});
        for (field, value) in odd {
            match field.split_once('/') {
                Some((outer, inner)) => e[outer][inner] = value,
                None => e[field] = value,
            }
        }
        e
    })
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 2000, failure_persistence: None, ..Default::default() })]

    #[test]
    fn a_file_name_is_only_a_name(sent in text(), ending in "[a-z0-9]{1,8}") {
        for sent in [sent.clone(), format!("{}.{ending}", sent.repeat(4))] {
            let name = file_name(&sent);
            let path = std::path::Path::new(&name);
            prop_assert_eq!(path.components().count(), 1);
            prop_assert_eq!(path.file_name().and_then(|n| n.to_str()), Some(name.as_str()));
            prop_assert!(!name.starts_with('.') && name.chars().count() <= 120);
            let unseen = name.chars().any(|c| c.is_control() || ('\u{202a}'..='\u{202e}').contains(&c));
            prop_assert!(!unseen);
            prop_assert_eq!(file_name(&name), name);
        }
        let name = file_name(&format!("a{}.{ending}", sent.replace(['/', '\\'], "").repeat(4)));
        prop_assert!(name.ends_with(&format!(".{ending}")), "{}", name);
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 300, failure_persistence: None, ..Default::default() })]

    /// Whatever is typed is looked for, and is never a command to the search.
    #[test]
    fn any_words_can_be_searched(typed in text()) {
        let (_dir, store) = store();
        let r = Reader { store: &store, owner: "@owner:x".into(), blocked: Default::default(), pictures: false };
        if let Err(e) = r.search(&typed, &SearchFilter { limit: 5, ..Default::default() }) {
            prop_assert_eq!(e.to_string(), "empty search");
        }
    }

    /// One message nobody foresaw must not stop all the others: the indexer
    /// would ask for the same ones again and again.
    #[test]
    fn no_message_stops_the_index(events in vec(event(), 1..12)) {
        let (_dir, store) = store();
        let ix = Indexer { store: &store, owner: "@owner:x".into() };
        let bridge = json!({"type":"m.bridge","state_key":"b","content":{"protocol":{"id":"signal"}}});
        let answer = json!({"next_batch":"s","rooms":{"join":{"!a:x":{"state":{"events":[bridge]},"timeline":{"events":events}}}}});
        prop_assert!(ix.apply_sync(&answer).is_ok());
        for pictures in [true, false] {
            let r = Reader { store: &store, owner: "@owner:x".into(), blocked: Default::default(), pictures };
            prop_assert!(r.read_chat("!a:x", 50, None, None, None).is_ok() || r.list_chats(&ChatFilter::default()).is_ok());
            r.list_chats(&ChatFilter { limit: 50, ..Default::default() }).unwrap();
            r.stats(None).unwrap();
        }
    }

    /// Chats are hidden from agents one by one or by network, and messages
    /// answer each other across chats. Whatever an agent asks, no word of a
    /// hidden one comes back.
    #[test]
    fn nothing_of_a_hidden_chat_comes_back(
        chats in vec(0..NETWORKS.len(), 1..6),
        messages in vec((0..6usize, proptest::option::of(0..20usize), any::<bool>()), 1..20),
        networks in proptest::sample::subsequence(NETWORKS.to_vec(), 0..3),
        hidden in vec(any::<bool>(), 6),
    ) {
        let (_dir, store) = store();
        let ix = Indexer { store: &store, owner: "@owner:x".into() };
        let blocked = AgentAccess {
            networks: networks.iter().map(|n| n.to_string()).collect(),
            chats: (0..chats.len()).filter(|i| hidden[*i]).map(|i| format!("!{i}:x")).collect(),
        };
        let hides = |chat: usize| hidden[chat] || networks.contains(&NETWORKS[chats[chat]]);
        // Every word of a chat says which one it is from.
        let word = |chat: usize| format!("{}{}", if hides(chat) { "secret" } else { "open" }, ["one", "two", "three", "four", "five", "six"][chat]);
        for (i, network) in chats.iter().enumerate() {
            let own: Vec<Value> = messages.iter().enumerate().filter(|(_, m)| m.0 % chats.len() == i).map(|(n, (_, about, file))| {
                let mut content = json!({"msgtype": if *file { "m.image" } else { "m.text" }, "body": word(i), "url": "mxc://x/y"});
                if let Some(a) = about {
                    content["m.relates_to"] = json!({"m.in_reply_to": {"event_id": format!("${a}")}});
                }
                json!({"type":"m.room.message","event_id":format!("${n}"),"sender":format!("@{}:x", word(i)),"origin_server_ts":n,"content":content})
            }).collect();
            // Someone in every chat of a network, and someone only in this one.
            let member = |who: &str| json!({"type":"m.room.member","state_key":format!("@{who}:x"),"content":{"membership":"join","displayname":who}});
            let state = json!([member("everywhere"), member(&word(i)), {"type":"m.bridge","state_key":"b","content":{"protocol":{"id":NETWORKS[*network]}}},
                {"type":"m.room.name","state_key":"","content":{"name":word(i)}},
                {"type":"m.room.topic","state_key":"","content":{"topic":word(i)}}]);
            ix.apply_sync(&json!({"rooms":{"join":{format!("!{i}:x"):{"state":{"events":state},"timeline":{"events":own}}}}})).unwrap();
        }
        let r = Reader { store: &store, owner: "@owner:x".into(), blocked, pictures: false };
        let mut said = r.list_chats(&ChatFilter { limit: 50, ..Default::default() }).unwrap().to_string();
        said += &r.stats(None).unwrap().to_string();
        for words in ["secret", "open"] {
            said += &r.search(words, &SearchFilter { limit: 50, ..Default::default() }).unwrap().to_string();
        }
        for chat in 0..chats.len() {
            let read = r.read_chat(&format!("!{chat}:x"), 50, None, None, None);
            prop_assert_eq!(read.is_err(), hides(chat));
            said += &read.map(|c| c.to_string()).unwrap_or_default();
        }
        let contacts = Contacts::load(&r, AddressBooks::default()).unwrap();
        said += &contacts.list(&ContactFilter { limit: 50, ..Default::default() }).unwrap().to_string();
        for chat in 0..chats.len() {
            let about = contacts.chat(&format!("!{chat}:x"), 50, &r.blocked);
            prop_assert_eq!(about.is_err(), hides(chat));
            let person = contacts.one(&word(chat)).map(|c| c.to_string()).ok();
            prop_assert_eq!(person.is_none(), hides(chat));
            said += &format!("{}{}", about.unwrap_or_default(), person.unwrap_or_default());
        }
        prop_assert!(!said.contains("secret"), "{}", said);
        prop_assert_eq!(said.contains("open"), (0..chats.len()).any(|c| !hides(c)));
        for network in networks {
            prop_assert!(!said.contains(network), "{}: {}", network, said);
        }
    }
}
