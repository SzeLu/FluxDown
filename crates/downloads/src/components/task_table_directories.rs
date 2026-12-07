use gpui::{Pixels, SharedString, px};

use super::{DownloadTableDelegate, VisibleRow, groups::Entity, row_at};
use crate::model::{
    DownloadTaskView,
    directory_tree::{DirectoryItem, DirectoryKind, DirectoryRow, flatten},
};

impl DownloadTableDelegate {
    pub(crate) fn directory_root(&self) -> &str {
        &self.default_save_dir
    }

    pub(crate) fn set_directory_context(&mut self, root: String) {
        if self.default_save_dir != root {
            self.default_save_dir = root;
            self.view_dirty = true;
        }
    }

    fn directory_item(&self, task: &DownloadTaskView) -> DirectoryItem {
        DirectoryItem {
            path: task.save_dir.clone(),
            root: self.default_save_dir.clone(),
            scope: String::new(),
            scope_label: String::new(),
            count: 1,
        }
    }

    pub(super) fn push_directories(
        &mut self,
        visible: &mut Vec<VisibleRow>,
        entities: &[Entity],
        local: &[DownloadTaskView],
    ) {
        let items: Vec<DirectoryItem> = entities
            .iter()
            .map(|entity| match *entity {
                Entity::Task(id) => row_at(local, id)
                    .map(|task| self.directory_item(task))
                    .unwrap_or_default(),
                Entity::Group(ix) => {
                    self.group_rows
                        .get(ix)
                        .map_or_else(DirectoryItem::default, |group| DirectoryItem {
                            path: self
                                .groups
                                .get(&group.id)
                                .map(|meta| meta.save_dir.clone())
                                .unwrap_or_default(),
                            root: self.default_save_dir.clone(),
                            scope: String::new(),
                            scope_label: String::new(),
                            count: group.members.len(),
                        })
                }
            })
            .collect();
        for row in flatten(&items, |key| self.prefs.is_group_collapsed(key)) {
            match row {
                DirectoryRow::Header {
                    key,
                    label,
                    path,
                    depth,
                    count,
                    kind,
                } => {
                    let label = match kind {
                        DirectoryKind::Default => self.strings.directory_default.clone(),
                        DirectoryKind::External => self.strings.directory_external.clone(),
                        DirectoryKind::Unknown => self.strings.directory_unknown.clone(),
                        DirectoryKind::Scope | DirectoryKind::Folder => SharedString::from(label),
                    };
                    let collapsed = self.prefs.is_group_collapsed(&key);
                    if !path.is_empty() {
                        self.directory_paths.insert(visible.len(), path);
                    }
                    visible.push(VisibleRow::GroupHeader {
                        key,
                        label,
                        count,
                        collapsed,
                    });
                    self.directory_depths.push(depth);
                }
                DirectoryRow::Item { index, .. } => {
                    if let Some(&entity) = entities.get(index) {
                        self.push_entity(visible, entity);
                        self.directory_depths.resize(visible.len(), 0);
                    }
                }
            }
        }
    }

    pub(super) fn directory_indent(&self, row_ix: usize) -> Pixels {
        px(
            self.directory_depths.get(row_ix).copied().unwrap_or(0) as f32
                * super::groups::TREE_INDENT
                * self.text_scale.get(),
        )
    }
}
