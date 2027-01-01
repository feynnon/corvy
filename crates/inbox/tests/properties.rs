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

    /// Chats are hidden from agents one by one or by network, or are locked, messages answer
    /// each other across chats, and the address books know everyone. Whatever
    /// an agent asks, no word and no number of a hidden chat comes back.
    #[test]
    fn nothing_of_a_hidden_chat_comes_back(
        chats in vec(chat(), 1..6),
        // Two chats that are with one person.
        same in proptest::option::of((0..6usize, 0..6usize)),
        messages in vec((0..6usize, proptest::option::of(0..20usize), any::<bool>()), 1..20),
        networks in proptest::sample::subsequence(NETWORKS.to_vec(), 0..3),
        hidden in vec(any::<bool>(), 6),
        locked in vec(any::<bool>(), 6),
    ) {
        let (dir, store) = store();
        let ix = Indexer { store: &store, owner: "@owner:x".into() };
        let blocked = AgentAccess {
            networks: networks.iter().map(|n| n.to_string()).collect(),
            chats: (0..chats.len()).filter(|i| hidden[*i]).map(|i| format!("!{i}:x")).collect(),
        };
        let hides = |i: usize| hidden[i] || locked[i] || networks.contains(&NETWORKS[chats[i].network]);
        // Every word of a chat says which one it is from.
        let word = |i: usize| format!("{}{}", if hides(i) { "secret" } else { "open" }, ["one", "two", "three", "four", "five", "six"][i]);
        let same = same.filter(|(a, b)| a.max(b) < &chats.len() && chats[*a].network != chats[*b].network);
        let number = |i: usize| format!("1202555010{}", same.filter(|(_, b)| *b == i).map_or(i, |(a, _)| a));
        // Whoever is saved is known without a group, so also if it is hidden.
        let saved = |i: usize| chats[i].saved && !(chats[i].group && hides(i));
        // The person's id on the network, and what the address book has.
        let mut books = [("signal", SIGNAL.to_string()), ("whatsapp", WHATSAPP.to_string())];
        let id = |i: usize| match (NETWORKS[chats[i].network], chats[i].known_by) {
            ("whatsapp", 2) => number(i),
            ("whatsapp", _) => format!("lid-{}", word(i)),
            ("signal", 1) => format!("pni_{}", word(i)),
            _ => word(i),
        };
        for i in 0..chats.len() {
            let (w, n) = (word(i), number(i));
            let name = if saved(i) { w.clone() } else { String::new() };
            match (NETWORKS[chats[i].network], chats[i].known_by) {
                ("whatsapp", by) => {
                    if by == 0 {
                        books[1].1 += &format!("INSERT INTO whatsmeow_lid_map VALUES ('{w}', '{n}');");
                    }
                    books[1].1 += &format!("INSERT INTO whatsmeow_contacts VALUES ('{n}@s.whatsapp.net', '', '{name}', 'push{w}', '');
                        INSERT INTO whatsmeow_contacts VALUES ('{w}@lid', '', '', 'push{w}', '');");
                }
                ("signal", 1) => books[0].1 += &format!("INSERT INTO signalmeow_recipients VALUES (NULL, '{w}', '+{n}', '', '{name}', 'push{w}');"),
                ("signal", _) => books[0].1 += &format!("INSERT INTO signalmeow_recipients VALUES ('{w}', NULL, '+{n}', '', '{name}', 'push{w}');"),
                _ => {}
            }
        }
        for (network, sql) in books {
            let folder = dir.path().join(network);
            std::fs::create_dir(&folder).unwrap();
            rusqlite::Connection::open(folder.join("bridge.db")).unwrap().execute_batch(&format!("PRAGMA synchronous = OFF; BEGIN; {sql} COMMIT;")).unwrap();
        }
        for (i, c) in chats.iter().enumerate() {
            let network = NETWORKS[c.network];
            // As Matrix writes ids: "_" is "__".
            let person = format!("@{network}_{}:x", id(i).replace('_', "__"));
            let own: Vec<Value> = messages.iter().enumerate().filter(|(_, m)| m.0 % chats.len() == i).map(|(n, (_, about, file))| {
                let mut content = json!({"msgtype": if *file { "m.image" } else { "m.text" }, "body": word(i), "url": "mxc://x/y"});
                if let Some(a) = about {
                    content["m.relates_to"] = json!({"m.in_reply_to": {"event_id": format!("${a}")}});
                }
                json!({"type":"m.room.message","event_id":format!("${n}"),"sender":person,"origin_server_ts":n,"content":content})
            }).collect();
            let member = |id: &str, name: &str| json!({"type":"m.room.member","state_key":id,"content":{"membership":"join","displayname":name}});
            let mut state = vec![member(&person, &word(i)), json!({"type":"m.bridge","state_key":"b","content":{"protocol":{"id":network}}}),
                json!({"type":"m.room.name","state_key":"","content":{"name":word(i)}}),
                json!({"type":"m.room.topic","state_key":"","content":{"topic":word(i)}})];
            if c.group {
                // Someone in every group of a network.
                state.push(member(&format!("@{network}_everywhere:x"), "everywhere"));
            }
            let room = format!("!{i}:x");
            ix.apply_sync(&json!({"rooms":{"join":{&room:{"state":{"events":state},"timeline":{"events":own}}}}})).unwrap();
            store.set_room_flag(&room, "is_dm", (c.marked && !c.group) as i64).unwrap();
            if c.left {
                store.ensure_room(&room, "leave").unwrap();
            }
            store.lock(&room, locked[i]).unwrap();
        }
        let r = Reader { store: &store, owner: "@owner:x".into(), blocked, pictures: false };
        let mut said = r.list_chats(&ChatFilter { limit: 50, ..Default::default() }).unwrap().to_string();
        said += &r.stats(None).unwrap().to_string();
        for words in ["secret", "open"] {
            said += &r.search(words, &SearchFilter { limit: 50, ..Default::default() }).unwrap().to_string();
        }
        for i in 0..chats.len() {
            let read = r.read_chat(&format!("!{i}:x"), 50, None, None, None);
            prop_assert_eq!(read.is_err(), hides(i));
            said += &read.map(|c| c.to_string()).unwrap_or_default();
        }
        let contacts = Contacts::load(&r, AddressBooks::read(dir.path())).unwrap();
        said += &contacts.list(&ContactFilter { limit: 50, ..Default::default() }).unwrap().to_string();
        for (i, c) in chats.iter().enumerate() {
            let about = contacts.chat(&format!("!{i}:x"), 50, &r.blocked);
            prop_assert_eq!(about.is_err(), hides(i) || c.left);
            said += &about.unwrap_or_default().to_string();
            for who in [word(i), format!("push{}", word(i)), format!("{}:{}", NETWORKS[c.network], id(i))] {
                let person = contacts.one(&who).map(|c| c.to_string()).ok();
                if hides(i) {
                    prop_assert_eq!(&person, &None, "{}", who);
                } else if !c.left && who.contains(':') {
                    prop_assert!(person.is_some(), "{} is lost", who);
                }
                said += &person.unwrap_or_default();
            }
        }
        prop_assert!(!said.contains("secret"), "{}", said);
        for i in (0..chats.len()).filter(|i| hides(*i)) {
            let open_elsewhere = (0..chats.len()).any(|j| !hides(j) && number(j) == number(i));
            prop_assert!(open_elsewhere || !said.contains(&number(i)), "{}: {}", number(i), said);
        }
        prop_assert_eq!(said.contains("open"), (0..chats.len()).any(|i| !hides(i)));
        for network in networks {
            prop_assert!(!said.contains(network), "{}: {}", network, said);
        }
    }
}

const WHATSAPP: &str = "CREATE TABLE user_login (id TEXT); CREATE TABLE whatsmeow_lid_map (lid TEXT, pn TEXT);
    CREATE TABLE whatsmeow_contacts (their_jid TEXT, first_name TEXT, full_name TEXT, push_name TEXT, business_name TEXT);";
const SIGNAL: &str = "CREATE TABLE user_login (id TEXT); CREATE TABLE signalmeow_recipients
    (aci_uuid TEXT, pni_uuid TEXT, e164_number TEXT, nickname TEXT, contact_name TEXT, profile_name TEXT);";

/// A chat with one person, or a group with one more.
#[derive(Debug, Clone)]
struct Chat {
    network: usize,
    group: bool,
    /// The server says it is a chat of two; it doesn't always.
    marked: bool,
    /// WhatsApp: an id of its own with the number (0) or without (1), or the
    /// number (2). Signal: its id, or one that only stands for the number (1).
    known_by: u8,
    saved: bool,
    /// The user has left it.
    left: bool,
}

fn chat() -> impl Strategy<Value = Chat> {
    (0..NETWORKS.len(), any::<bool>(), any::<bool>(), 0..3u8, any::<bool>(), proptest::bool::weighted(0.2))
        .prop_map(|(network, group, marked, known_by, saved, left)| Chat { network, group, marked, known_by, saved, left })
}
