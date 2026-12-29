//! Hierarchy of the local logs, derived from what Windows declares about each one.
//!
//! The Windows event viewer names its folders after the provider that owns a log
//! and not after the log. Only the five logs of `WINDOWS_LOGS` have a place of
//! their own. Any other name, known or not, ends up in some folder.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use rustyevents::service::ChannelInfo;

use super::text;

/// Logs that Windows lists apart, in its order.
const WINDOWS_LOGS: [&str; 5] = [
    "Application",
    "Security",
    "Setup",
    "System",
    "ForwardedEvents",
];

/// Separates the folders of a key. Neither providers nor logs can contain it.
pub(super) const SEPARATOR: char = '\\';

/// Names that the providers declare for display, by provider.
pub(super) type Titles = HashMap<Arc<str>, Option<String>>;

pub(super) enum Node {
    Folder(Folder),
    Log(Leaf),
}

pub(super) struct Folder {
    pub(super) label: String,
    /// Path of the labels, which identifies the folder between sessions.
    pub(super) key: String,
    pub(super) children: Vec<Node>,
}

/// A log and its position in the catalog.
pub(super) struct Leaf {
    pub(super) label: String,
    pub(super) channel: usize,
}

#[derive(Default)]
pub(super) struct Tree {
    pub(super) windows: Vec<Node>,
    pub(super) applications: Vec<Node>,
}

/// A visible line of a list of nodes.
pub(super) enum Line<'a> {
    Folder { folder: &'a Folder, open: bool },
    Log(&'a Leaf),
}

/// Which logs are listed and which folders show their content.
pub(super) struct View<'a> {
    pub(super) keep: &'a dyn Fn(usize) -> bool,
    pub(super) expanded: &'a HashSet<String>,
    /// Ignores `expanded`, so that every kept log is visible.
    pub(super) open_all: bool,
}

impl Tree {
    pub(super) fn new(channels: &[ChannelInfo], titles: &Titles) -> Self {
        let mut tree = Self::default();
        for name in WINDOWS_LOGS {
            let position = channels
                .iter()
                .position(|channel| channel.name.eq_ignore_ascii_case(name));
            tree.windows.extend(position.map(|channel| {
                Node::Log(Leaf {
                    label: text::log_name(name).into(),
                    channel,
                })
            }));
        }
        for (index, channel) in channels.iter().enumerate() {
            if is_windows_log(&channel.name) {
                continue;
            }
            let title = titles.get(&channel.publisher).and_then(Option::as_deref);
            let (folders, leaf) = place(&channel.name, &channel.publisher, title);
            let mut children = &mut tree.applications;
            let mut key = String::new();
            for label in folders {
                if !key.is_empty() {
                    key.push(SEPARATOR);
                }
                key.push_str(label);
                children = open_folder(children, label, &key);
            }
            children.push(Node::Log(Leaf {
                label: text::log_name(leaf).into(),
                channel: index,
            }));
        }
        arrange(&mut tree.applications, channels);
        tree
    }

    pub(super) fn find(&self, key: &str) -> Option<&Folder> {
        fn find<'a>(nodes: &'a [Node], key: &str) -> Option<&'a Folder> {
            nodes.iter().find_map(|node| match node {
                Node::Folder(folder) if folder.key == key => Some(folder),
                Node::Folder(folder) => find(&folder.children, key),
                Node::Log(_) => None,
            })
        }
        find(&self.applications, key)
    }
}

/// Visits the visible lines in order, with their depth.
pub(super) fn walk<'a>(
    nodes: &'a [Node],
    depth: usize,
    view: &View<'_>,
    visit: &mut dyn FnMut(usize, Line<'a>),
) {
    for node in nodes {
        match node {
            Node::Folder(folder) if contains(folder, view.keep) => {
                let open = view.open_all || view.expanded.contains(&folder.key);
                visit(depth, Line::Folder { folder, open });
                if open {
                    walk(&folder.children, depth + 1, view, visit);
                }
            }
            Node::Log(leaf) if (view.keep)(leaf.channel) => visit(depth, Line::Log(leaf)),
            _ => {}
        }
    }
}

/// Collects the keys of the folders inside some nodes.
pub(super) fn keys(nodes: &[Node], found: &mut Vec<String>) {
    for node in nodes {
        if let Node::Folder(folder) = node {
            found.push(folder.key.clone());
            keys(&folder.children, found);
        }
    }
}

pub(super) fn is_windows_log(name: &str) -> bool {
    WINDOWS_LOGS
        .iter()
        .any(|known| name.eq_ignore_ascii_case(known))
}

fn contains(folder: &Folder, keep: &dyn Fn(usize) -> bool) -> bool {
    folder.children.iter().any(|node| match node {
        Node::Folder(folder) => contains(folder, keep),
        Node::Log(leaf) => keep(leaf.channel),
    })
}

fn open_folder<'a>(nodes: &'a mut Vec<Node>, label: &str, key: &str) -> &'a mut Vec<Node> {
    let known = nodes.iter().position(
        |node| matches!(node, Node::Folder(folder) if folder.label.eq_ignore_ascii_case(label)),
    );
    let index = known.unwrap_or_else(|| {
        nodes.push(Node::Folder(Folder {
            label: label.into(),
            key: key.into(),
            children: Vec::new(),
        }));
        nodes.len() - 1
    });
    match &mut nodes[index] {
        Node::Folder(folder) => &mut folder.children,
        Node::Log(_) => unreachable!("the position is the one of a folder"),
    }
}

/// Sorts every folder and tells apart the logs that would share a name in it.
fn arrange(nodes: &mut [Node], channels: &[ChannelInfo]) {
    let mut names: HashMap<String, usize> = HashMap::new();
    for node in nodes.iter() {
        if let Node::Log(leaf) = node {
            *names.entry(leaf.label.to_lowercase()).or_default() += 1;
        }
    }
    for node in nodes.iter_mut() {
        match node {
            Node::Folder(folder) => arrange(&mut folder.children, channels),
            Node::Log(leaf) if names[&leaf.label.to_lowercase()] > 1 => {
                leaf.label = channels[leaf.channel].name.to_string();
            }
            Node::Log(_) => {}
        }
    }
    nodes.sort_by_cached_key(|node| match node {
        Node::Folder(folder) => text::fold(&folder.label),
        Node::Log(leaf) => text::fold(&leaf.label),
    });
}

/// Finds the folders of a log and its name inside them.
///
/// A provider is called `Company-Product-Component`, where the component can have
/// more hyphens. Its title is preferred if it follows the same pattern.
fn place<'a>(name: &'a str, publisher: &'a str, title: Option<&'a str>) -> (Vec<&'a str>, &'a str) {
    let company = |text: &'a str| text.split(['-', '/']).next().unwrap_or(text);
    let owner = match (publisher, name.split_once('/')) {
        ("", Some((owner, _))) => owner,
        (publisher, _) => publisher,
    };
    // A translated title can change the order of the words, which would invent a company.
    let title = title.filter(|title| {
        title.matches('-').count() >= 2
            && [owner, name]
                .iter()
                .any(|known| company(title).eq_ignore_ascii_case(company(known)))
    });
    let folders = title
        .unwrap_or(owner)
        .splitn(3, '-')
        .map(str::trim)
        .filter(|label| !label.is_empty())
        .collect();
    let inside = name
        .get(..owner.len())
        .filter(|start| !owner.is_empty() && start.eq_ignore_ascii_case(owner))
        .and_then(|_| name[owner.len()..].strip_prefix(['/', '-']))
        .or_else(|| Some(name.split_once('/')?.1))
        .filter(|rest| !rest.is_empty());
    (folders, inside.unwrap_or(name))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustyevents::{domain::Cancellation, eventlog};

    fn channel(name: &str, publisher: &str) -> ChannelInfo {
        ChannelInfo {
            publisher: publisher.into(),
            ..ChannelInfo::unknown(name)
        }
    }

    fn listed(nodes: &[Node], view: &View<'_>) -> Vec<usize> {
        let mut channels = Vec::new();
        walk(nodes, 0, view, &mut |_, line| {
            if let Line::Log(leaf) = line {
                channels.push(leaf.channel);
            }
        });
        channels
    }

    #[test]
    fn logs_take_the_path_of_the_windows_viewer() {
        let long = "Microsoft-Windows-Application-Experience";
        for (name, publisher, title, folders, leaf) in [
            (
                "Microsoft-Windows-TaskScheduler/Operational",
                "Microsoft-Windows-TaskScheduler",
                None,
                "Microsoft|Windows|TaskScheduler",
                "Operational",
            ),
            // The name has no slash, or nothing in common with its provider.
            (
                "Microsoft-Windows-Hyper-V-VMMS-Admin",
                "Microsoft-Windows-Hyper-V-VMMS",
                None,
                "Microsoft|Windows|Hyper-V-VMMS",
                "Admin",
            ),
            (
                "SMSApi",
                "Microsoft-Windows-Mobile-Broadband-Experience-SmsApi",
                None,
                "Microsoft|Windows|Mobile-Broadband-Experience-SmsApi",
                "SMSApi",
            ),
            (
                &format!("{long}/Program-Compatibility-Assistant/Trace"),
                long,
                None,
                "Microsoft|Windows|Application-Experience",
                "Program-Compatibility-Assistant/Trace",
            ),
            // Titles that Windows shows, and one whose translation breaks the pattern.
            (
                "Microsoft-Windows-LSA/Operational",
                "LsaSrv",
                Some("Microsoft-Windows-LSA"),
                "Microsoft|Windows|LSA",
                "Operational",
            ),
            (
                "Microsoft-Windows-Authentication User Interface/Operational",
                "Microsoft-Windows-Shell-AuthUI",
                Some("Interfaz de usuario de Microsoft-Windows-Authentication"),
                "Microsoft|Windows|Shell-AuthUI",
                "Operational",
            ),
            ("OpenSSH/Admin", "OpenSSH", None, "OpenSSH", "Admin"),
            ("Contoso/A/B", "", None, "Contoso", "A/B"),
            ("Visual Studio", "", None, "", "Visual Studio"),
            // Shapes that nobody should use, which must not get lost either.
            ("", "", None, "", ""),
            ("-/", "-", None, "", "-/"),
            ("ñ", "Ññ", None, "Ññ", "ñ"),
        ] {
            let (found, name) = place(name, publisher, title);
            assert_eq!((found.join("|").as_str(), name), (folders, leaf));
        }
    }

    #[test]
    fn logs_with_the_same_name_in_a_folder_stay_apart() {
        let channels = [
            channel("A-B-C/Same", "A-B-C"),
            channel("Other/Same", "A-B-C"),
            channel("a-b-c/Debug", "a-b-c"),
        ];
        let tree = Tree::new(&channels, &Titles::new());
        let folder = tree.find("A\\B\\C").unwrap();
        let mut labels: Vec<_> = folder
            .children
            .iter()
            .map(|node| match node {
                Node::Log(leaf) => leaf.label.clone(),
                Node::Folder(folder) => folder.key.clone(),
            })
            .collect();
        labels.sort();
        assert_eq!(labels.len(), 3);
        assert!(labels.contains(&"A-B-C/Same".into()));
        assert!(labels.contains(&"Other/Same".into()));
    }

    #[test]
    fn every_log_of_this_computer_is_in_the_tree_exactly_once() {
        let names = eventlog::enumerate_channels(&Cancellation::default()).unwrap();
        let channels: Vec<_> = names
            .iter()
            .map(|name| {
                let owner = eventlog::channel_properties(name).map(|it| it.publisher);
                channel(name, &owner.unwrap_or_default())
            })
            .collect();
        let mut titles = Titles::new();
        for channel in &channels {
            titles
                .entry(channel.publisher.clone())
                .or_insert_with_key(|name| eventlog::publisher_title(name, 0).ok().flatten());
        }
        for titles in [Titles::new(), titles] {
            let tree = Tree::new(&channels, &titles);
            // Opening one folder after another, as the user does, reveals all of them.
            let mut expanded = Vec::new();
            keys(&tree.applications, &mut expanded);
            let folders = expanded.len();
            let expanded: HashSet<_> = expanded.into_iter().collect();
            assert_eq!(expanded.len(), folders, "two folders share a key");
            let view = View {
                keep: &|_| true,
                expanded: &expanded,
                open_all: false,
            };
            let mut found = listed(&tree.windows, &view);
            found.extend(listed(&tree.applications, &view));
            found.sort_unstable();
            assert_eq!(found, (0..channels.len()).collect::<Vec<_>>());
        }
    }
}
