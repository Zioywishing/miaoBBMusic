//! Read-only data projection and host-authoritative action resolution for
//! `Favorites` (local folders, cloud folders, folder picker, PGC, and timeline).

#![forbid(unsafe_code)]

use std::collections::HashMap;

use serde_json::{Value, json};

use crate::{
    bindings::{Program, media_image::MediaImageStore, ui_intents::FavoritesActionOp},
    library::{FolderHit, MenuSlot, Picker},
    model::{Action, Button, Page, Route},
};

use super::{
    cover,
    library::{
        RowRef, Source, Video, action_contains_method, action_runs, find_video_by_id,
        gate_required, hydrate_library_page, project_library_video_item, queue_action,
        resolve_video_add_watch_later, resolve_video_block_author, resolve_video_enqueue,
        resolve_video_organize, resolve_video_queue_next, resolve_video_remove,
        switch_library_top_tab,
    },
    list, num, s, video_id,
};

fn button_has_cloud_edit(btn: &Button, field: &str) -> bool {
    match &btn.action {
        Action::Input { submit, .. } => {
            matches!(&**submit, Action::Run("cloudFavorites.edit", body) if body[field] == "$input")
        }
        Action::Confirm(_, inner) if field == "isPrivate" => {
            matches!(&**inner, Action::Run("cloudFavorites.edit", body) if body["isPrivate"].is_boolean())
        }
        _ => false,
    }
}

// Preorder with parent indices preserves identity even when names are duplicated.
fn collect_folders<'a>(
    node: &'a Value,
    parent: Option<usize>,
    nodes: &mut Vec<(&'a Value, Option<usize>)>,
) {
    if !node.is_object() {
        return;
    }
    let index = nodes.len();
    nodes.push((node, parent));
    for child in list(&node["children"]) {
        collect_folders(child, Some(index), nodes);
    }
}

fn active_local_folder_id<'a>(route: &'a Route, page: &'a Page) -> &'a str {
    page.extra["folderId"]
        .as_str()
        .unwrap_or_else(|| s(&route.params["folderId"]))
}

fn local_entries(page: &Page) -> Vec<Video<'_>> {
    let lookup: HashMap<_, _> = list(&page.extra["favoriteVideos"])
        .iter()
        .map(|item| (video_id(item), item))
        .collect();
    page.folders
        .videos
        .iter()
        .filter_map(|hit| {
            let row = RowRef::from_folder(hit);
            let item = *lookup.get(s(&row.route()?.params["videoId"]))?;
            Some(Video {
                row,
                item,
                unavailable: item["invalid"] == true,
            })
        })
        .collect()
}

fn cloud_entries(page: &Page) -> Vec<Video<'_>> {
    page.folders
        .videos
        .iter()
        .zip(list(&page.extra["items"]))
        .map(|(hit, item)| Video {
            unavailable: hit.open == Action::None,
            row: RowRef::from_folder(hit),
            item,
        })
        .collect()
}

fn picker_row_business_id(row: &FolderHit, page: &Page) -> Option<String> {
    if let Some(fid) = RowRef::from_folder(row)
        .route()
        .map(|r| s(&r.params["folderId"]))
        .filter(|v| !v.is_empty())
    {
        return Some(fid.to_owned());
    }
    for btn in &row.buttons {
        let inner = match &btn.action {
            Action::Confirm(_, inner) => inner.as_ref(),
            other => other,
        };
        match inner {
            Action::Run("favorite.addVideo" | "favorite.removeVideo", body) => {
                let fid = s(&body["folderId"]);
                if !fid.is_empty() {
                    return Some(fid.to_owned());
                }
            }
            Action::Run("cloudFavorites.deal", body) => {
                let fid = list(&body["addFolderIds"])
                    .first()
                    .or_else(|| list(&body["delFolderIds"]).first())
                    .map(num)
                    .unwrap_or(0);
                if fid > 0 {
                    return Some(fid.to_string());
                }
            }
            Action::Run(
                "cloudFavorites.copyResources" | "cloudFavorites.moveResources",
                body,
            ) => {
                let fid = num(&body["targetFolderId"]);
                if fid > 0 {
                    return Some(fid.to_string());
                }
            }
            _ => {}
        }
    }
    if let Some(folder) = list(&page.extra["folders"]).get(row.source) {
        let fid_str = s(&folder["id"]);
        if !fid_str.is_empty() {
            return Some(fid_str.to_owned());
        }
        let fid_num = num(&folder["id"]);
        if fid_num > 0 {
            return Some(fid_num.to_string());
        }
    }
    None
}

fn is_external_cloud(route: &Route, page: &Page) -> bool {
    if page.extra["_access"]["external"] == true {
        return true;
    }
    route.name == "favorites"
        && s(&route.params["tab"]) == "cloud"
        && route.params["readOnly"] == true
        && route.params["subscribed"] != true
        && num(&route.params["folderId"]) > 0
}

fn is_organize_mode(route: &Route) -> bool {
    num(&route.params["srcFolderId"]) > 0
}

fn is_picker_mode(route: &Route, page: &Page) -> bool {
    (!s(&route.params["pick"]).is_empty() || is_organize_mode(route)) && !gate_required(page)
}

fn read_picker(vm: &Program, route: &Route, page: &Page, pending: bool, loading: bool) -> Picker {
    Picker::read(
        vm,
        &route.params,
        page.folders.nodes.iter().map(|r| r.buttons.first()),
        pending,
        loading,
    )
    .unwrap_or_default()
}

fn cloud_folder_capabilities(
    folder: &Value,
    node: Option<&FolderHit>,
    page: Option<&Page>,
    external: bool,
) -> Value {
    let buttons = node.map_or(&[][..], |hit| hit.buttons.as_slice());
    let collected = folder["ownership"] == "collected";
    let is_default = folder["isDefault"] == true;
    let has_folder = folder.is_object();
    let menu_has_edits = page.is_none_or(|p| {
        p.folders.menu.is_empty()
            || p.folders
                .menu
                .iter()
                .any(|slot| matches!(slot, MenuSlot::Edits(_)))
    });
    let menu_has_delete = page.is_none_or(|p| {
        p.folders.menu.is_empty()
            || p.folders
                .menu
                .iter()
                .any(|slot| matches!(slot, MenuSlot::Delete(_)))
    });
    let menu_has_detach = page.is_none_or(|p| {
        p.folders.menu.is_empty()
            || p.folders
                .menu
                .iter()
                .any(|slot| matches!(slot, MenuSlot::Detach))
    });
    let can_edit_title = menu_has_edits
        && (buttons.iter().any(|b| button_has_cloud_edit(b, "title"))
            || (!external && !collected && !is_default && has_folder && buttons.is_empty()));
    let can_edit_intro = menu_has_edits
        && (buttons.iter().any(|b| button_has_cloud_edit(b, "intro"))
            || (!external && !collected && !is_default && has_folder && buttons.is_empty()));
    let can_toggle_privacy = menu_has_edits
        && (buttons
            .iter()
            .any(|b| button_has_cloud_edit(b, "isPrivate"))
            || (!external && !collected && !is_default && has_folder && buttons.is_empty()));
    let can_delete = menu_has_delete
        && (buttons
            .iter()
            .any(|b| action_runs(&b.action, "cloudFavorites.delete"))
            || (!external && !collected && !is_default && has_folder && buttons.is_empty()));
    let menu_bound_unsub = page.is_some_and(|p| {
        p.folders.menu.iter().any(|slot| {
            matches!(slot, MenuSlot::Bound(b) if action_runs(&b.action, "cloudFavorites.unsubscribe"))
        })
    });
    let can_unsubscribe = menu_bound_unsub
        || (menu_has_detach
            && (buttons
                .iter()
                .any(|b| action_runs(&b.action, "cloudFavorites.unsubscribe"))
                || (collected && buttons.is_empty())));
    let can_import_local = match page {
        Some(p) => {
            p.folders.menu.iter().any(|slot| {
                matches!(slot, MenuSlot::Bound(b) if action_contains_method(&b.action, "cloudFavorites.importLocal"))
            }) || (p.folders.menu.is_empty()
                && (num(&folder["mediaCount"]) > 0 || num(&p.extra["mediaCount"]) > 0))
        }
        None => num(&folder["mediaCount"]) > 0,
    };
    let can_export_m3u8 = page.is_some_and(|p| {
        p.folders.menu.iter().any(|slot| {
            matches!(slot, MenuSlot::Bound(b) if action_contains_method(&b.action, "library.exportM3u8"))
        })
    });
    let can_refresh = match page {
        Some(p) => {
            p.folders
                .menu
                .iter()
                .any(|slot| matches!(slot, MenuSlot::Bound(b) if b.action == Action::Refresh))
                || (p.folders.menu.is_empty() && (has_folder || num(&p.extra["folderId"]) > 0))
        }
        None => true,
    };

    json!({
        "canEditTitle": can_edit_title,
        "canEditIntro": can_edit_intro,
        "canTogglePrivacy": can_toggle_privacy,
        "canDelete": can_delete,
        "canUnsubscribe": can_unsubscribe,
        "canImportLocal": can_import_local,
        "canExportM3u8": can_export_m3u8,
        "canRefresh": can_refresh,
    })
}

/// Builds the read-only `FavoritesProjection` JSON for `Favorites` (all 5 modes).
#[allow(clippy::too_many_arguments)]
pub(crate) fn favorites_projection(
    vm: &Program,
    route: &Route,
    page: &Page,
    loading: bool,
    pending: bool,
    coarse: bool,
    initial_scroll_y: f32,
    media_images: &mut MediaImageStore,
) -> Value {
    let hydrated = hydrate_library_page(vm, route, page, loading);
    let page = hydrated.as_ref();
    let tab = s(&route.params["tab"]);
    let gate = gate_required(page);
    let organize = is_organize_mode(route);
    let picker = is_picker_mode(route, page);
    let mode = if picker {
        "picker"
    } else if tab == "cloud" {
        "cloud"
    } else if tab == "pgc" {
        "pgc"
    } else if tab == "timeline" {
        "timeline"
    } else {
        "local"
    };

    let mut local_payload = Value::Null;
    let mut cloud_payload = Value::Null;
    let mut picker_payload = Value::Null;
    let mut pgc_payload = Value::Null;
    let mut timeline_payload = Value::Null;

    match mode {
        "picker" => {
            let cloud = tab == "cloud";
            let kind = if !organize {
                "pick"
            } else {
                match s(&route.params["mode"]) {
                    "move" => "move",
                    "copy" => "copy",
                    _ => "transfer",
                }
            };
            let draft = if !organize {
                read_picker(vm, route, page, pending, loading)
            } else {
                Picker::default()
            };
            let mut local_nodes = Vec::new();
            if !cloud {
                collect_folders(&page.extra["favorites"], None, &mut local_nodes);
            }
            let entries = &page.folders.nodes;
            let picker_loading = entries.is_empty() && loading;
            let rows: Vec<Value> = entries
                .iter()
                .enumerate()
                .map(|(index, row)| {
                    let fid =
                        picker_row_business_id(row, page).unwrap_or_else(|| index.to_string());
                    let media_count = if cloud {
                        list(&page.extra["folders"])
                            .get(row.source)
                            .and_then(|f| f["mediaCount"].as_u64())
                            .unwrap_or(row.media_count)
                    } else {
                        local_nodes
                            .iter()
                            .find(|(node, _)| s(&node["id"]) == fid)
                            .filter(|(node, _)| node["videoIds"].is_array())
                            .map(|(node, _)| list(&node["videoIds"]).len() as u64)
                            .unwrap_or(row.media_count)
                    };
                    let (checked, can_click) = if organize {
                        let has_action = match kind {
                            "move" => row
                                .buttons
                                .iter()
                                .any(|b| action_runs(&b.action, "cloudFavorites.moveResources")),
                            "copy" => row
                                .buttons
                                .iter()
                                .any(|b| action_runs(&b.action, "cloudFavorites.copyResources")),
                            _ => !row.buttons.is_empty(),
                        };
                        (false, has_action)
                    } else {
                        let (sel, act) = draft
                            .choices
                            .get(index)
                            .cloned()
                            .unwrap_or((false, Action::None));
                        (sel, act != Action::None)
                    };
                    json!({
                        "index": index,
                        "id": fid,
                        "title": row.title,
                        "mediaCount": media_count,
                        "checked": checked,
                        "isPrivate": row.private,
                        "disabled": pending || !can_click,
                    })
                })
                .collect();
            let (can_cancel, can_submit) = draft
                .buttons
                .as_ref()
                .map_or((false, false), |(cancel, submit)| {
                    (*cancel != Action::None, *submit != Action::None)
                });
            picker_payload = json!({
                "cloud": cloud,
                "kind": kind,
                "organize": organize,
                "sourceTitle": s(&route.params["sourceTitle"]),
                "canSubmit": !pending && can_submit,
                "canCancel": !pending && can_cancel,
                "canCreate": organize && !page.folders.create.is_empty(),
                "error": !picker_loading && entries.is_empty() && page.extra["pickerError"] == true,
                "loading": picker_loading,
                "pending": pending,
                "rows": rows,
            });
        }
        "cloud" => {
            if !gate {
                let external = is_external_cloud(route, page);
                let raw_folders = list(&page.extra["folders"]);
                let folder_rows: Vec<_> = page
                    .folders
                    .nodes
                    .iter()
                    .filter_map(|node| Some((raw_folders.get(node.source)?, node)))
                    .collect();
                let param_fid = num(&route.params["folderId"]);
                let selected = page.extra["folderId"]
                    .as_u64()
                    .or_else(|| s(&page.extra["folderId"]).parse().ok())
                    .unwrap_or(param_fid);
                let current = folder_rows
                    .iter()
                    .find(|(f, _)| num(&f["id"]) == selected)
                    .copied();
                let folders: Vec<Value> = folder_rows
                    .iter()
                    .map(|&(folder, node)| {
                        let fid = num(&folder["id"]);
                        let cover_asset = if node.image.is_empty() {
                            String::new()
                        } else {
                            media_images.register_asset(&node.image)
                        };
                        let capabilities =
                            cloud_folder_capabilities(folder, Some(node), None, external);
                        json!({
                            "id": fid.to_string(),
                            "title": node.title,
                            "intro": s(&folder["intro"]),
                            "ownerName": s(&folder["ownerName"]),
                            "mediaCount": num(&folder["mediaCount"]),
                            "coverAsset": cover_asset,
                            "active": fid == selected,
                            "isPrivate": folder["isPrivate"] == true,
                            "ownership": s(&folder["ownership"]),
                            "capabilities": capabilities,
                        })
                    })
                    .collect();
                let current_folder = current.map_or(&Value::Null, |(f, _)| f);
                let detail_title = if !s(&current_folder["title"]).is_empty() {
                    s(&current_folder["title"])
                } else {
                    s(&page.extra["title"])
                };
                let detail_owner_name = if !s(&current_folder["ownerName"]).is_empty() {
                    s(&current_folder["ownerName"])
                } else {
                    s(&page.extra["ownerName"])
                };
                let detail_subscribed = current_folder["ownership"] == "collected"
                    || page.extra["isSubscribed"] == true
                    || route.params["subscribed"] == true;
                let media_count = current_folder["mediaCount"]
                    .as_u64()
                    .unwrap_or_else(|| num(&page.extra["mediaCount"]));
                let detail_intro = if !s(&current_folder["intro"]).is_empty() {
                    s(&current_folder["intro"])
                } else {
                    s(&page.extra["intro"])
                };
                let detail_capabilities = cloud_folder_capabilities(
                    current_folder,
                    current.map(|(_, node)| node),
                    Some(page),
                    external,
                );
                let keyword = s(&route.params["keyword"]);
                let active_order = match s(&route.params["order"]) {
                    "view" => "view",
                    "pubtime" => "pubtime",
                    _ => "mtime",
                };
                let entries = cloud_entries(page);
                let videos: Vec<Value> = entries
                    .iter()
                    .enumerate()
                    .map(|(idx, &v)| {
                        project_library_video_item(idx, v, Source::Cloud, media_images)
                    })
                    .collect();
                cloud_payload = json!({
                    "external": external,
                    "folders": folders,
                    "activeFolderId": if selected > 0 { selected.to_string() } else { String::new() },
                    "hasFolderParam": param_fid > 0,
                    "detailTitle": detail_title,
                    "detailOwnerName": detail_owner_name,
                    "detailSubscribed": detail_subscribed,
                    "detailIntro": detail_intro,
                    "detailPrivate": current_folder["isPrivate"] == true,
                    "mediaCount": media_count,
                    "canCreate": !page.folders.create.is_empty(),
                    "detailCapabilities": detail_capabilities,
                    "keyword": keyword,
                    "activeOrder": active_order,
                    "videos": videos,
                    "resourcesError": page.extra["resourcesError"] == true,
                    "loading": loading && current.is_none() && entries.is_empty(),
                    "hasMore": page.next.is_some(),
                });
            }
        }
        "pgc" => {
            let follow_type = match num(&route.params["followType"]) {
                2 => 2u8,
                _ => 1u8,
            };
            let follow_status = (num(&route.params["followStatus"]) as u8).min(3);
            let entries = list(&page.extra["items"]);
            let records = entries.len();
            let pgc_loading = loading && records == 0;
            let total = page.extra["total"]
                .as_u64()
                .or_else(|| s(&page.extra["total"]).parse::<u64>().ok())
                .unwrap_or(records as u64);
            let items: Vec<Value> = if gate || pgc_loading {
                Vec::new()
            } else {
                entries
                    .iter()
                    .enumerate()
                    .map(|(index, item)| {
                        let season_id = num(&item["seasonId"]);
                        let raw_cover = cover(item);
                        let cover_asset = if raw_cover.is_empty() {
                            String::new()
                        } else {
                            media_images.register_asset(raw_cover)
                        };
                        json!({
                            "index": index,
                            "seasonId": season_id.to_string(),
                            "mediaKey": if season_id > 0 { format!("ss{season_id}") } else { String::new() },
                            "title": s(&item["title"]),
                            "coverAsset": cover_asset,
                            "seasonTypeName": s(&item["seasonTypeName"]),
                            "indexShow": s(&item["indexShow"]),
                            "rawProgress": s(&item["progress"]),
                            "followStatus": num(&item["followStatus"]),
                        })
                    })
                    .collect()
            };
            pgc_payload = json!({
                "authRequired": gate,
                "followType": follow_type,
                "followStatus": follow_status,
                "total": total,
                "loading": !gate && pgc_loading,
                "hasMore": page.next.is_some(),
                "items": items,
            });
        }
        "timeline" => {
            let timeline_type = match num(&route.params["timelineType"]) {
                4 => 4u8,
                _ => 1u8,
            };
            let days = list(&page.extra["days"]);
            let req_date = s(&route.params["date"]);
            let selected_idx = page.extra["_library"]["index"]
                .as_u64()
                .map(|v| v as usize)
                .filter(|&i| i < days.len())
                .or_else(|| {
                    if req_date.is_empty() {
                        None
                    } else {
                        days.iter().position(|d| s(&d["date"]) == req_date)
                    }
                })
                .or_else(|| days.iter().position(|d| d["isToday"] == true))
                .unwrap_or(0);
            let selected_date = days
                .get(selected_idx)
                .map(|d| s(&d["date"]))
                .unwrap_or(req_date);
            let projected_days: Vec<Value> = days
                .iter()
                .map(|day| {
                    json!({
                        "date": s(&day["date"]),
                        "dayOfWeek": num(&day["dayOfWeek"]),
                        "isToday": day["isToday"] == true,
                        "episodeCount": list(&day["episodes"]).len(),
                    })
                })
                .collect();
            let episodes = days
                .get(selected_idx)
                .map_or(&[][..], |d| list(&d["episodes"]));
            let items: Vec<Value> = page
                .calendar
                .iter()
                .enumerate()
                .filter_map(|(index, slot)| {
                    let item = episodes.get(slot.index)?;
                    let raw_cover = cover(item);
                    let cover_asset = if raw_cover.is_empty() {
                        String::new()
                    } else {
                        media_images.register_asset(raw_cover)
                    };
                    let media_key = match &slot.action {
                        Action::Go(r) | Action::Replace(r) if r.name == "detail" => {
                            s(&r.params["videoId"]).to_owned()
                        }
                        _ => String::new(),
                    };
                    Some(json!({
                        "index": index,
                        "mediaKey": media_key,
                        "title": s(&item["title"]),
                        "coverAsset": cover_asset,
                        "pubTime": s(&item["pubTime"]),
                        "stateText": slot.state,
                        "published": slot.published,
                        "followsText": s(&item["follows"]),
                    }))
                })
                .collect();
            timeline_payload = json!({
                "timelineType": timeline_type,
                "selectedDate": selected_date,
                "days": projected_days,
                "loading": loading && days.is_empty(),
                "items": items,
            });
        }
        _ => {
            let folder_list = &page.folders.nodes;
            let active_id = active_local_folder_id(route, page);
            let has_folder_param = !s(&route.params["folderId"]).is_empty();
            let root_id = s(&page.extra["favorites"]["id"]);
            let mut nodes = Vec::new();
            collect_folders(&page.extra["favorites"], None, &mut nodes);
            let selected = nodes
                .iter()
                .position(|(node, _)| s(&node["id"]) == active_id)
                .unwrap_or(0);
            let selected_node = nodes
                .get(selected)
                .map_or(&page.extra["favorites"], |(node, _)| *node);
            let mut ancestry = Vec::new();
            let mut cursor = nodes.get(selected);
            while let Some((node, parent)) = cursor {
                ancestry.push(json!({"id": s(&node["id"]), "name": s(&node["name"])}));
                cursor = parent.and_then(|index| nodes.get(index));
            }
            ancestry.reverse();
            let can_create = page
                .folders
                .create
                .first()
                .is_some_and(|b| b.action != Action::None);
            let can_create_child = page
                .folders
                .create
                .get(1)
                .is_some_and(|b| b.action != Action::None);
            let can_export_json = page.folders.menu.iter().any(|slot| {
                matches!(slot, MenuSlot::Bound(b) if action_contains_method(&b.action, "library.exportJson"))
            });
            let can_export_m3u8 = page.folders.menu.iter().any(|slot| {
                matches!(slot, MenuSlot::Bound(b) if action_contains_method(&b.action, "library.exportM3u8"))
            });
            let folders: Vec<Value> = folder_list
                .iter()
                .filter_map(|hit| {
                    let r = RowRef::from_folder(hit).route()?;
                    let fid = s(&r.params["folderId"]);
                    let cover_asset = if hit.image.is_empty() {
                        String::new()
                    } else {
                        media_images.register_asset(&hit.image)
                    };
                    let node_val = nodes
                        .iter()
                        .find(|(node, _)| s(&node["id"]) == fid)
                        .map(|(node, _)| *node);
                    let media_count = node_val
                        .filter(|node| node["videoIds"].is_array())
                        .map(|node| list(&node["videoIds"]).len() as u64)
                        .unwrap_or(hit.media_count);
                    let is_root = !root_id.is_empty() && fid == root_id;
                    let has_rename_btn = hit
                        .buttons
                        .iter()
                        .any(|b| action_runs(&b.action, "favorite.renameNode"));
                    let has_delete_btn = hit
                        .buttons
                        .iter()
                        .any(|b| action_runs(&b.action, "favorite.deleteNode"));
                    let can_rename = !is_root
                        && (has_rename_btn || (!root_id.is_empty() && hit.buttons.is_empty()));
                    let can_delete = !is_root
                        && (has_delete_btn || (!root_id.is_empty() && hit.buttons.is_empty()));
                    let can_folder_create_child = can_create
                        || can_create_child
                        || (!fid.is_empty() && page.folders.create.is_empty());
                    let can_folder_export_m3u8 =
                        if fid == active_id && !page.folders.menu.is_empty() {
                            can_export_m3u8
                        } else {
                            media_count > 0
                        };
                    Some(json!({
                        "id": fid,
                        "title": hit.title,
                        "mediaCount": media_count,
                        "coverAsset": cover_asset,
                        "active": fid == active_id,
                        "isPrivate": hit.private,
                        "canRename": can_rename,
                        "canDelete": can_delete,
                        "canCreateChild": can_folder_create_child,
                        "canExportM3u8": can_folder_export_m3u8,
                        "canExportJson": can_export_json,
                    }))
                })
                .collect();
            let child_folders: Vec<Value> = list(&selected_node["children"])
                .iter()
                .map(|node| {
                    json!({
                        "id": s(&node["id"]),
                        "name": s(&node["name"]),
                    })
                })
                .collect();
            let entries = local_entries(page);
            let videos: Vec<Value> = entries
                .iter()
                .enumerate()
                .map(|(idx, &v)| {
                    project_library_video_item(idx, v, Source::Local, media_images)
                })
                .collect();
            let detail_loading = loading && entries.is_empty() && !selected_node.is_object();
            let folder_loading = loading && folder_list.is_empty();
            local_payload = json!({
                "folders": folders,
                "activeFolderId": active_id,
                "hasFolderParam": has_folder_param,
                "ancestry": ancestry,
                "canCreate": can_create,
                "canCreateChild": can_create_child,
                "canExportJson": can_export_json,
                "canExportM3u8": can_export_m3u8,
                "childFolders": child_folders,
                "videos": videos,
                "loading": detail_loading,
                "folderLoading": folder_loading,
            });
        }
    }

    json!({
        "mode": mode,
        "organize": organize,
        "authRequired": gate,
        "loading": loading,
        "pending": pending,
        "coarse": coarse,
        "initialScrollY": initial_scroll_y.max(0.0),
        "local": local_payload,
        "cloud": cloud_payload,
        "picker": picker_payload,
        "pgc": pgc_payload,
        "timeline": timeline_payload,
    })
}

/// Resolves a closed-enum `FavoritesActionOp` into a host-authoritative `Action`.
pub(crate) fn resolve_favorites_action(
    op: &FavoritesActionOp,
    vm: &Program,
    route: &Route,
    page: &Page,
    pending: bool,
    queue_visible: bool,
) -> Action {
    let hydrated = hydrate_library_page(vm, route, page, false);
    let page = hydrated.as_ref();
    let tab = s(&route.params["tab"]);
    let organize = is_organize_mode(route);
    let picker = is_picker_mode(route, page);

    match op {
        FavoritesActionOp::SwitchTopTab { tab: next } => {
            let draft = if picker && !organize {
                read_picker(vm, route, page, pending, false)
            } else {
                Picker::default()
            };
            let mut action = switch_library_top_tab(next, picker && !organize, pending, &draft);
            if organize
                && let Action::Replace(ref mut r) = action
            {
                r.params["pick"] = json!("");
            }
            action
        }
        FavoritesActionOp::SelectFolder {
            scope,
            folder_id,
            replace,
        } => {
            if *scope == "cloud" {
                let target_fid = folder_id.parse::<u64>().unwrap_or(0);
                let found = page.folders.nodes.iter().find(|hit| {
                    RowRef::from_folder(hit)
                        .route()
                        .is_some_and(|r| num(&r.params["folderId"]) == target_fid)
                });
                found.map_or_else(
                    || {
                        let r = Route::new(
                            "favorites",
                            json!({ "tab": "cloud", "folderId": folder_id }),
                        );
                        if *replace {
                            Action::Replace(r)
                        } else {
                            Action::Go(r)
                        }
                    },
                    |hit| match &hit.open {
                        Action::Go(r) if *replace => Action::Replace(r.clone()),
                        other => other.clone(),
                    },
                )
            } else {
                let next = page
                    .folders
                    .nodes
                    .iter()
                    .find_map(|hit| {
                        let r = RowRef::from_folder(hit).route()?;
                        (r.name == "favorites" && s(&r.params["folderId"]) == folder_id)
                            .then(|| r.clone())
                    })
                    .unwrap_or_else(|| Route::new("favorites", json!({ "folderId": folder_id })));
                if *replace {
                    Action::Replace(next)
                } else {
                    Action::Go(next)
                }
            }
        }
        FavoritesActionOp::SetCloudOrder { order } => {
            let mut params = route.params.clone();
            let actual = page.extra["folderId"]
                .as_u64()
                .or_else(|| s(&page.extra["folderId"]).parse().ok())
                .unwrap_or_else(|| num(&route.params["folderId"]));
            if actual > 0 {
                params["folderId"] = json!(actual);
            }
            params["order"] = json!(order);
            Action::Replace(Route::new("favorites", params))
        }
        FavoritesActionOp::SetCloudKeyword { keyword } => {
            let mut params = route.params.clone();
            let actual = page.extra["folderId"]
                .as_u64()
                .or_else(|| s(&page.extra["folderId"]).parse().ok())
                .unwrap_or_else(|| num(&route.params["folderId"]));
            if actual > 0 {
                params["folderId"] = json!(actual);
            }
            if keyword.trim().is_empty() {
                params["keyword"] = Value::Null;
            } else {
                params["keyword"] = json!(keyword.trim());
            }
            Action::Replace(Route::new("favorites", params))
        }
        FavoritesActionOp::CreateLocalFolder { parent_id, name } => {
            let trimmed_name = name.trim();
            if trimmed_name.is_empty() {
                return Action::None;
            }
            let root_id = s(&page.extra["favorites"]["id"]);
            let parent = parent_id
                .as_deref()
                .map(str::trim)
                .filter(|v| !v.is_empty())
                .unwrap_or(if root_id.is_empty() { "root" } else { root_id });
            Action::Run(
                "favorite.createFolder",
                json!({ "parentId": parent, "name": trimmed_name }),
            )
        }
        FavoritesActionOp::RenameLocalFolder { folder_id, name } => {
            let fid = folder_id.trim();
            let trimmed_name = name.trim();
            let root_id = s(&page.extra["favorites"]["id"]);
            if fid.is_empty() || trimmed_name.is_empty() || (!root_id.is_empty() && fid == root_id)
            {
                return Action::None;
            }
            Action::Run(
                "favorite.renameNode",
                json!({ "nodeId": fid, "name": trimmed_name }),
            )
        }
        FavoritesActionOp::DeleteLocalFolder { folder_id } => {
            let fid = folder_id.trim();
            let root_id = s(&page.extra["favorites"]["id"]);
            if fid.is_empty() || (!root_id.is_empty() && fid == root_id) {
                return Action::None;
            }
            Action::Run("favorite.deleteNode", json!({ "nodeId": fid }))
        }
        FavoritesActionOp::CreateCloudFolder { title, is_private } => {
            let trimmed_title = title.trim();
            if trimmed_title.is_empty() {
                return Action::None;
            }
            Action::Run(
                "cloudFavorites.create",
                json!({ "title": trimmed_title, "isPrivate": is_private }),
            )
        }
        FavoritesActionOp::EditCloudFolder {
            folder_id,
            title,
            intro,
            is_private,
        } => {
            let Some(fid) = folder_id.trim().parse::<u64>().ok().filter(|&v| v > 0) else {
                return Action::None;
            };
            let Some(folder) = list(&page.extra["folders"])
                .iter()
                .find(|f| num(&f["id"]) == fid)
            else {
                return Action::None;
            };
            if folder["ownership"] == "collected" || folder["isDefault"] == true {
                return Action::None;
            }
            let ownership = s(&folder["ownership"]);
            if ownership.is_empty() {
                return Action::None;
            }
            let existing_title = s(&folder["title"]);
            let existing_intro = s(&folder["intro"]);
            let existing_private = folder["isPrivate"] == true;
            let next_title = title.as_deref().map(str::trim).unwrap_or(existing_title);
            if next_title.is_empty() {
                return Action::None;
            }
            let next_intro = intro.as_deref().unwrap_or(existing_intro);
            let next_private = is_private.unwrap_or(existing_private);
            Action::Run(
                "cloudFavorites.edit",
                json!({
                    "folderId": fid,
                    "title": next_title,
                    "intro": next_intro,
                    "isPrivate": next_private,
                    "isDefault": false,
                    "ownership": ownership,
                }),
            )
        }
        FavoritesActionOp::DeleteCloudFolder { folder_id } => {
            let Some(fid) = folder_id.trim().parse::<u64>().ok().filter(|&v| v > 0) else {
                return Action::None;
            };
            let Some(folder) = list(&page.extra["folders"])
                .iter()
                .find(|f| num(&f["id"]) == fid)
            else {
                return Action::None;
            };
            if folder["ownership"] == "collected" || folder["isDefault"] == true {
                return Action::None;
            }
            let ownership = s(&folder["ownership"]);
            if ownership.is_empty() {
                return Action::None;
            }
            Action::Run(
                "cloudFavorites.delete",
                json!({ "folderId": fid, "isDefault": false, "ownership": ownership }),
            )
        }
        FavoritesActionOp::UnsubscribeCloudFolder { folder_id } => {
            let Some(fid) = folder_id.trim().parse::<u64>().ok().filter(|&v| v > 0) else {
                return Action::None;
            };
            Action::Run("cloudFavorites.unsubscribe", json!({ "folderId": fid }))
        }
        FavoritesActionOp::ImportCloudFolder {
            folder_id,
            target_folder_id,
            name,
        } => {
            let Some(fid) = folder_id.trim().parse::<u64>().ok().filter(|&v| v > 0) else {
                return Action::None;
            };
            let trimmed_name = name.as_deref().map(str::trim).filter(|v| !v.is_empty());
            let trimmed_target = target_folder_id
                .as_deref()
                .map(str::trim)
                .filter(|v| !v.is_empty());
            let root_id = s(&page.extra["favorites"]["id"]);
            let default_parent = if root_id.is_empty() { "root" } else { root_id };
            let payload = if let Some(new_name) = trimmed_name {
                json!({
                    "folderId": fid,
                    "parentId": trimmed_target.unwrap_or(default_parent),
                    "name": new_name,
                })
            } else if let Some(target_id) = trimmed_target {
                json!({
                    "folderId": fid,
                    "targetId": target_id,
                })
            } else {
                let fallback_name = list(&page.extra["folders"])
                    .iter()
                    .find(|f| num(&f["id"]) == fid)
                    .map(|f| s(&f["title"]))
                    .filter(|v| !v.is_empty())
                    .unwrap_or_else(|| s(&page.extra["title"]));
                if fallback_name.is_empty() {
                    return Action::None;
                }
                json!({
                    "folderId": fid,
                    "parentId": default_parent,
                    "name": fallback_name,
                })
            };
            Action::Run("cloudFavorites.importLocal", payload)
        }
        FavoritesActionOp::ExportFolderM3u8 { scope, folder_id } => {
            let fid = folder_id.trim();
            if *scope != "local" || fid.is_empty() {
                return Action::None;
            }
            Action::Input {
                label: String::new(),
                initial: String::new(),
                submit: Box::new(Action::Run(
                    "library.exportM3u8",
                    json!({ "nodeId": fid, "path": "$input" }),
                )),
            }
        }
        FavoritesActionOp::OrganizeTransfer {
            target_folder_id,
            mode,
        } => {
            if pending || !organize {
                return Action::None;
            }
            let Some(target_fid) = target_folder_id
                .trim()
                .parse::<u64>()
                .ok()
                .filter(|&v| v > 0)
            else {
                return Action::None;
            };
            let src_fid = num(&route.params["srcFolderId"]);
            let aid = num(&route.params["aid"]);
            if src_fid == 0 || src_fid == target_fid || aid == 0 {
                return Action::None;
            }
            let target_is_collected = list(&page.extra["folders"])
                .iter()
                .find(|f| num(&f["id"]) == target_fid)
                .is_some_and(|f| f["ownership"] == "collected");
            if target_is_collected {
                return Action::None;
            }
            let method = match *mode {
                "move" => "cloudFavorites.moveResources",
                "copy" => "cloudFavorites.copyResources",
                _ => return Action::None,
            };
            Action::Run(
                method,
                json!({
                    "srcFolderId": src_fid,
                    "targetFolderId": target_fid,
                    "aids": [aid],
                }),
            )
        }
        FavoritesActionOp::PlayAll { ids } | FavoritesActionOp::EnqueueAll { ids } => {
            let start = matches!(op, FavoritesActionOp::PlayAll { .. });
            let entries = if tab == "cloud" {
                cloud_entries(page)
            } else {
                local_entries(page)
            };
            let items: Vec<Value> = if let Some(ordered_ids) = ids {
                ordered_ids
                    .iter()
                    .filter_map(|id| find_video_by_id(&entries, id))
                    .filter(|v| !v.unavailable && v.row.route().is_some_and(|r| r.name == "detail"))
                    .map(|v| v.queue())
                    .collect()
            } else {
                entries
                    .iter()
                    .filter(|v| !v.unavailable && v.row.route().is_some_and(|r| r.name == "detail"))
                    .map(Video::queue)
                    .collect()
            };
            queue_action(start, &items)
        }
        FavoritesActionOp::OpenVideo { id } => {
            let entries = if tab == "cloud" {
                cloud_entries(page)
            } else {
                local_entries(page)
            };
            find_video_by_id(&entries, id)
                .filter(|v| !v.unavailable)
                .map_or(Action::None, |v| v.row.open.clone())
        }
        FavoritesActionOp::RemoveVideo { id } => {
            let entries = if tab == "cloud" {
                cloud_entries(page)
            } else {
                local_entries(page)
            };
            find_video_by_id(&entries, id).map_or(Action::None, resolve_video_remove)
        }
        FavoritesActionOp::OpenVideoAuthor { mid } => {
            Action::Go(Route::new("space", json!({ "mid": mid })))
        }
        FavoritesActionOp::QueueNext { id } => {
            if !queue_visible {
                return Action::None;
            }
            let entries = if tab == "cloud" {
                cloud_entries(page)
            } else {
                local_entries(page)
            };
            find_video_by_id(&entries, id).map_or(Action::None, resolve_video_queue_next)
        }
        FavoritesActionOp::Enqueue { id } => {
            if !queue_visible {
                return Action::None;
            }
            let entries = if tab == "cloud" {
                cloud_entries(page)
            } else {
                local_entries(page)
            };
            find_video_by_id(&entries, id).map_or(Action::None, resolve_video_enqueue)
        }
        FavoritesActionOp::AddWatchLater { id } => {
            let entries = if tab == "cloud" {
                cloud_entries(page)
            } else {
                local_entries(page)
            };
            find_video_by_id(&entries, id).map_or(Action::None, resolve_video_add_watch_later)
        }
        FavoritesActionOp::BlockAuthor { id } => {
            let entries = if tab == "cloud" {
                cloud_entries(page)
            } else {
                local_entries(page)
            };
            find_video_by_id(&entries, id).map_or(Action::None, resolve_video_block_author)
        }
        FavoritesActionOp::OrganizeVideo { id, mode } => {
            let entries = if tab == "cloud" {
                cloud_entries(page)
            } else {
                local_entries(page)
            };
            find_video_by_id(&entries, id).map_or(Action::None, |v| resolve_video_organize(v, mode))
        }
        FavoritesActionOp::PickerToggle { id } => {
            if pending {
                return Action::None;
            }
            let target_id = id.trim();
            if target_id.is_empty() {
                return Action::None;
            }
            let Some(resolved_index) = page.folders.nodes.iter().position(|row| {
                picker_row_business_id(row, page).as_deref() == Some(target_id)
            }) else {
                return Action::None;
            };
            if organize {
                let kind = s(&route.params["mode"]);
                page.folders
                    .nodes
                    .get(resolved_index)
                    .map(|row| match kind {
                        "move" => row
                            .buttons
                            .iter()
                            .find_map(|btn| {
                                action_runs(&btn.action, "cloudFavorites.moveResources")
                                    .then(|| btn.action.clone())
                            })
                            .unwrap_or(Action::None),
                        "copy" => row
                            .buttons
                            .iter()
                            .find_map(|btn| {
                                action_runs(&btn.action, "cloudFavorites.copyResources")
                                    .then(|| btn.action.clone())
                            })
                            .unwrap_or(Action::None),
                        _ => {
                            if row.buttons.is_empty() {
                                Action::None
                            } else {
                                Action::Menu(row.buttons.clone())
                            }
                        }
                    })
                    .unwrap_or(Action::None)
            } else {
                let draft = read_picker(vm, route, page, pending, false);
                draft
                    .choices
                    .get(resolved_index)
                    .map_or(Action::None, |(_, act)| act.clone())
            }
        }
        FavoritesActionOp::PickerSubmit => {
            if pending || organize {
                return Action::None;
            }
            let draft = read_picker(vm, route, page, pending, false);
            draft.buttons.map_or(Action::None, |(_, submit)| submit)
        }
        FavoritesActionOp::PickerCancel => {
            if pending {
                return Action::None;
            }
            if organize {
                return Action::Back;
            }
            let draft = read_picker(vm, route, page, pending, false);
            draft.buttons.map_or(Action::Back, |(cancel, _)| cancel)
        }
        FavoritesActionOp::PickerRetry => {
            if pending {
                Action::None
            } else {
                Action::Refresh
            }
        }
        FavoritesActionOp::SelectPgcTarget {
            tab: target_tab,
            follow_type,
            follow_status,
            timeline_type,
            date,
        } => {
            let mut params = json!({ "tab": target_tab });
            if let Some(ft) = follow_type {
                params["followType"] = json!(ft);
            }
            if let Some(fs) = follow_status {
                params["followStatus"] = json!(fs);
            }
            if let Some(tt) = timeline_type {
                params["timelineType"] = json!(tt);
            }
            if let Some(day) = date {
                params["date"] = json!(day);
            }
            Action::Replace(Route::new("favorites", params))
        }
        FavoritesActionOp::OpenSeason { index } => list(&page.extra["items"])
            .get(*index)
            .and_then(|item| {
                let season = num(&item["seasonId"]);
                (season > 0).then(|| {
                    Action::Go(Route::new(
                        "detail",
                        json!({ "videoId": format!("ss{season}") }),
                    ))
                })
            })
            .unwrap_or(Action::None),
        FavoritesActionOp::SetPgcFollowStatus { season_id, status } => {
            if *season_id == 0 || !matches!(*status, 1..=3) {
                return Action::None;
            }
            Action::Run(
                "pgc.followStatusUpdate",
                json!({ "seasonId": season_id, "status": status }),
            )
        }
        FavoritesActionOp::UnfollowSeason { season_id } => {
            if *season_id == 0 {
                return Action::None;
            }
            Action::Run(
                "pgc.follow",
                json!({ "seasonId": season_id, "follow": false }),
            )
        }
        FavoritesActionOp::OpenEpisode { index } => page
            .calendar
            .get(*index)
            .map_or(Action::None, |slot| slot.action.clone()),
        FavoritesActionOp::LoadMore => Action::Run("ui.append", Value::Null),
        FavoritesActionOp::Refresh => Action::Refresh,
        FavoritesActionOp::Back => Action::Back,
        FavoritesActionOp::GoLogin => Action::Go(Route::root("login")),
        FavoritesActionOp::GoSearch => Action::Go(Route::root("search")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_program() -> Program {
        crate::script::Script::new().unwrap().program()
    }

    #[test]
    fn favorites_gate_and_pgc_follow_auth_state() {
        let vm = test_program();
        let mut media = MediaImageStore::new();
        let mut page = Page::default();
        page.extra = json!({ "authRequired": true });

        let cloud = favorites_projection(
            &vm,
            &Route::new("favorites", json!({ "tab": "cloud" })),
            &page,
            false,
            false,
            false,
            0.0,
            &mut media,
        );
        assert_eq!(cloud["mode"], "cloud");
        assert_eq!(cloud["authRequired"], true);
        assert!(cloud["cloud"].is_null());
        assert!(cloud.get("gate").is_none());
        assert!(cloud.get("topTabs").is_none());

        let pgc = favorites_projection(
            &vm,
            &Route::new("favorites", json!({ "tab": "pgc" })),
            &page,
            false,
            false,
            false,
            0.0,
            &mut media,
        );
        assert_eq!(pgc["mode"], "pgc");
        assert_eq!(pgc["authRequired"], true);
        assert_eq!(pgc["pgc"]["authRequired"], true);
        assert_eq!(pgc["pgc"]["followType"], 1);
        assert_eq!(pgc["pgc"]["followStatus"], 0);
    }

    #[test]
    fn favorites_actions_resolve_strict_ids_ordered_play_all_and_direct_mutations() {
        let vm = test_program();
        let mut media = MediaImageStore::new();

        let mut page = Page::default();
        page.folders.nodes.push(FolderHit {
            title: "Root Folder".into(),
            media_count: 3,
            image: String::new(),
            open: Action::Go(Route::new("favorites", json!({ "folderId": "root" }))),
            buttons: vec![],
            source: 0,
            private: false,
        });
        page.folders.nodes.push(FolderHit {
            title: "Sub Folder".into(),
            media_count: 0,
            image: String::new(),
            open: Action::Go(Route::new("favorites", json!({ "folderId": "sub1" }))),
            buttons: vec![],
            source: 1,
            private: false,
        });
        for (source, vid) in ["BV1GAMMA", "BV1BETA", "BV1ALPHA"].into_iter().enumerate() {
            page.folders.videos.push(FolderHit {
                title: format!("Video {vid}"),
                media_count: 0,
                image: String::new(),
                open: Action::Go(Route::new("detail", json!({ "videoId": vid }))),
                buttons: vec![Button::new(
                    "remove",
                    Action::Confirm(
                        "confirm remove".into(),
                        Box::new(Action::Run(
                            "favorite.removeVideo",
                            json!({ "folderId": "root", "videoId": vid }),
                        )),
                    ),
                )],
                source,
                private: false,
            });
        }
        page.extra = json!({
            "folderId": "root",
            "favorites": {
                "id": "root",
                "name": "Root Folder",
                "videoIds": ["BV1GAMMA", "BV1BETA", "BV1ALPHA"],
                "children": [{ "id": "sub1", "name": "Sub Folder", "videoIds": [], "children": [] }]
            },
            "favoriteVideos": [
                { "videoId": "BV1GAMMA", "aid": 1001, "title": "Video BV1GAMMA", "durationMs": 1000, "authorId": 77, "authorName": "Host" },
                { "videoId": "BV1BETA", "title": "Video BV1BETA", "durationMs": 2000 },
                { "videoId": "BV1ALPHA", "title": "Video BV1ALPHA", "durationMs": 3000 },
            ]
        });
        let local_route = Route::new("favorites", json!({ "folderId": "root" }));
        let local_proj = favorites_projection(
            &vm,
            &local_route,
            &page,
            false,
            false,
            false,
            0.0,
            &mut media,
        );
        assert_eq!(local_proj["local"]["folders"][0]["canRename"], false);
        assert!(local_proj["local"].get("selectedPath").is_none());
        assert_eq!(
            local_proj["local"]["ancestry"],
            json!([{"id":"root","name":"Root Folder"}])
        );
        assert_eq!(local_proj["local"]["folders"][0]["canDelete"], false);
        assert_eq!(local_proj["local"]["folders"][1]["canRename"], true);
        assert_eq!(local_proj["local"]["folders"][1]["canDelete"], true);
        assert_eq!(local_proj["local"]["videos"][0]["canPlay"], true);
        assert_eq!(local_proj["local"]["videos"][0]["canOrganize"], false);

        // Ordered PlayAll respects caller-provided TS sorted/filtered order.
        let play_ordered = resolve_favorites_action(
            &FavoritesActionOp::PlayAll {
                ids: Some(vec!["BV1ALPHA".into(), "BV1GAMMA".into()]),
            },
            &vm,
            &local_route,
            &page,
            false,
            true,
        );
        match play_ordered {
            Action::Run("ui.playAll", payload) => {
                let vids: Vec<&str> = payload["items"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|v| v["videoId"].as_str().unwrap())
                    .collect();
                assert_eq!(vids, vec!["BV1ALPHA", "BV1GAMMA"]);
            }
            other => panic!("expected ordered ui.playAll, got {other:?}"),
        }

        // Strict id lookup resolves unwrapped direct Run for BV1ALPHA and rejects missing IDs.
        assert_eq!(
            resolve_favorites_action(
                &FavoritesActionOp::RemoveVideo {
                    id: "BV1ALPHA".into(),
                },
                &vm,
                &local_route,
                &page,
                false,
                true,
            ),
            Action::Run(
                "favorite.removeVideo",
                json!({ "folderId": "root", "videoId": "BV1ALPHA" }),
            )
        );
        assert_eq!(
            resolve_favorites_action(
                &FavoritesActionOp::RemoveVideo {
                    id: "BV1DELETED".into(),
                },
                &vm,
                &local_route,
                &page,
                false,
                true,
            ),
            Action::None
        );

        // Local folder write intents.
        assert_eq!(
            resolve_favorites_action(
                &FavoritesActionOp::CreateLocalFolder {
                    parent_id: None,
                    name: "New Folder".into(),
                },
                &vm,
                &local_route,
                &page,
                false,
                true,
            ),
            Action::Run(
                "favorite.createFolder",
                json!({ "parentId": "root", "name": "New Folder" }),
            )
        );
        assert_eq!(
            resolve_favorites_action(
                &FavoritesActionOp::RenameLocalFolder {
                    folder_id: "root".into(),
                    name: "Blocked".into(),
                },
                &vm,
                &local_route,
                &page,
                false,
                true,
            ),
            Action::None
        );
        assert_eq!(
            resolve_favorites_action(
                &FavoritesActionOp::RenameLocalFolder {
                    folder_id: "sub1".into(),
                    name: "Renamed".into(),
                },
                &vm,
                &local_route,
                &page,
                false,
                true,
            ),
            Action::Run(
                "favorite.renameNode",
                json!({ "nodeId": "sub1", "name": "Renamed" }),
            )
        );
        assert_eq!(
            resolve_favorites_action(
                &FavoritesActionOp::DeleteLocalFolder {
                    folder_id: "sub1".into(),
                },
                &vm,
                &local_route,
                &page,
                false,
                true,
            ),
            Action::Run("favorite.deleteNode", json!({ "nodeId": "sub1" }))
        );
        assert_eq!(
            resolve_favorites_action(
                &FavoritesActionOp::ExportFolderM3u8 {
                    scope: "local",
                    folder_id: "root".into(),
                },
                &vm,
                &local_route,
                &page,
                false,
                true,
            ),
            Action::Input {
                label: String::new(),
                initial: String::new(),
                submit: Box::new(Action::Run(
                    "library.exportM3u8",
                    json!({ "nodeId": "root", "path": "$input" }),
                )),
            }
        );

        // C1-03 semantic card actions resolve directly without Rust menu/confirm assembly.
        assert!(matches!(
            resolve_favorites_action(
                &FavoritesActionOp::QueueNext {
                    id: "BV1GAMMA".into(),
                },
                &vm,
                &local_route,
                &page,
                false,
                true,
            ),
            Action::Run("queue.insertNext", payload) if payload["videoId"] == "BV1GAMMA"
        ));
        assert!(matches!(
            resolve_favorites_action(
                &FavoritesActionOp::Enqueue {
                    id: "BV1GAMMA".into(),
                },
                &vm,
                &local_route,
                &page,
                false,
                true,
            ),
            Action::Run("ui.enqueueAll", payload) if payload["items"][0]["videoId"] == "BV1GAMMA"
        ));
        assert_eq!(
            resolve_favorites_action(
                &FavoritesActionOp::AddWatchLater {
                    id: "BV1GAMMA".into(),
                },
                &vm,
                &local_route,
                &page,
                false,
                true,
            ),
            Action::Run("watchLater.add", json!({ "videoId": "BV1GAMMA", "aid": 1001 }))
        );
        assert_eq!(
            resolve_favorites_action(
                &FavoritesActionOp::BlockAuthor {
                    id: "BV1GAMMA".into(),
                },
                &vm,
                &local_route,
                &page,
                false,
                true,
            ),
            Action::Run("blocklist.addUp", json!({ "mid": 77, "name": "Host" }))
        );

        // OrganizeVideo propagates mode ("move" | "copy") and sourceTitle onto the transfer route.
        let mut organize_page = Page::default();
        organize_page.folders.videos.push(FolderHit {
            title: "Cloud Clip".into(),
            media_count: 0,
            image: String::new(),
            open: Action::Go(Route::new("detail", json!({ "videoId": "BV1ORG1" }))),
            buttons: vec![Button::new(
                "transfer",
                Action::Go(Route::new(
                    "favorites",
                    json!({ "tab": "cloud", "srcFolderId": 2002, "aid": 9901 }),
                )),
            )],
            source: 0,
            private: false,
        });
        organize_page.extra = json!({
            "folderId": 2002,
            "items": [{ "videoId": "BV1ORG1", "aid": 9901, "title": "Cloud Clip" }]
        });
        let cloud_org_route = Route::new("favorites", json!({ "tab": "cloud", "folderId": 2002 }));
        let org_proj = favorites_projection(
            &vm,
            &cloud_org_route,
            &organize_page,
            false,
            false,
            false,
            0.0,
            &mut media,
        );
        assert_eq!(org_proj["cloud"]["videos"][0]["canOrganize"], true);
        assert_eq!(
            resolve_favorites_action(
                &FavoritesActionOp::OrganizeVideo {
                    id: "BV1ORG1".into(),
                    mode: "move",
                },
                &vm,
                &cloud_org_route,
                &organize_page,
                false,
                true,
            ),
            Action::Go(Route::new(
                "favorites",
                json!({
                    "tab": "cloud",
                    "srcFolderId": 2002,
                    "aid": 9901,
                    "mode": "move",
                    "sourceTitle": "Cloud Clip",
                }),
            ))
        );
    }

    #[test]
    fn picker_toggle_and_cloud_mutations_match_stable_ids() {
        let vm = test_program();
        let mut media = MediaImageStore::new();

        let mut picker_page = Page::default();
        picker_page.folders.nodes = vec![
            FolderHit {
                title: "Folder A".into(),
                media_count: 1,
                image: String::new(),
                open: Action::None,
                buttons: vec![Button::new(
                    "copy",
                    Action::Run(
                        "cloudFavorites.copyResources",
                        json!({ "srcFolderId": 1000, "targetFolderId": 2001, "aids": [77] }),
                    ),
                )],
                source: 0,
                private: false,
            },
            FolderHit {
                title: "Folder B".into(),
                media_count: 5,
                image: String::new(),
                open: Action::None,
                buttons: vec![Button::new(
                    "copy",
                    Action::Run(
                        "cloudFavorites.copyResources",
                        json!({ "srcFolderId": 1000, "targetFolderId": 2002, "aids": [77] }),
                    ),
                )],
                source: 1,
                private: true,
            },
        ];
        picker_page.extra = json!({
            "folders": [
                { "id": 2001, "title": "Folder A", "mediaCount": 1, "ownership": "collected", "intro": "A", "isPrivate": false },
                { "id": 2002, "title": "Folder B", "mediaCount": 5, "ownership": "created", "intro": "B", "isPrivate": true },
            ]
        });

        // C1-02: cloud folders projection emits raw order + ownership without Rust grouping/counts.
        let cloud_route = Route::new("favorites", json!({ "tab": "cloud", "folderId": 2002 }));
        let cloud_proj = favorites_projection(
            &vm,
            &cloud_route,
            &picker_page,
            false,
            false,
            false,
            0.0,
            &mut media,
        );
        assert!(cloud_proj["cloud"].get("createdCount").is_none());
        assert!(cloud_proj["cloud"].get("subscribedCount").is_none());
        assert_eq!(cloud_proj["cloud"]["folders"][0]["id"], "2001");
        assert_eq!(cloud_proj["cloud"]["folders"][0]["ownership"], "collected");
        assert!(cloud_proj["cloud"]["folders"][0].get("subscribed").is_none());
        assert_eq!(cloud_proj["cloud"]["folders"][1]["id"], "2002");
        assert_eq!(cloud_proj["cloud"]["folders"][1]["ownership"], "created");

        let picker_route = Route::new(
            "favorites",
            json!({ "tab": "cloud", "srcFolderId": 1000, "mode": "copy", "aid": 77 }),
        );
        let proj = favorites_projection(
            &vm,
            &picker_route,
            &picker_page,
            false,
            false,
            false,
            0.0,
            &mut media,
        );
        assert_eq!(proj["picker"]["rows"][0]["id"], "2001");
        assert_eq!(proj["picker"]["rows"][0]["mediaCount"], 1);
        assert_eq!(proj["picker"]["rows"][1]["id"], "2002");
        assert_eq!(proj["picker"]["rows"][1]["mediaCount"], 5);

        let mut partial = picker_page.clone();
        partial.extra["folders"][0]["mediaCount"] = Value::Null;
        partial.folders.nodes[0].title = "2027".into();
        partial.folders.nodes[0].media_count = 42;
        partial.folders.nodes[1].media_count = 99;
        let partial_proj = favorites_projection(
            &vm,
            &picker_route,
            &partial,
            false,
            false,
            false,
            0.0,
            &mut media,
        );
        assert_eq!(partial_proj["picker"]["rows"][0]["mediaCount"], 42);
        assert_eq!(partial_proj["picker"]["rows"][1]["mediaCount"], 5);

        assert_eq!(
            resolve_favorites_action(
                &FavoritesActionOp::PickerToggle { id: "2002".into() },
                &vm,
                &picker_route,
                &picker_page,
                false,
                true,
            ),
            Action::Run(
                "cloudFavorites.copyResources",
                json!({ "srcFolderId": 1000, "targetFolderId": 2002, "aids": [77] }),
            )
        );
        assert_eq!(
            resolve_favorites_action(
                &FavoritesActionOp::PickerToggle { id: "9999".into() },
                &vm,
                &picker_route,
                &picker_page,
                false,
                true,
            ),
            Action::None
        );

        // EditCloudFolder merges existing folder title/privacy when editing only intro.
        assert_eq!(
            resolve_favorites_action(
                &FavoritesActionOp::EditCloudFolder {
                    folder_id: "2002".into(),
                    title: None,
                    intro: Some("Updated Intro".into()),
                    is_private: None,
                },
                &vm,
                &picker_route,
                &picker_page,
                false,
                true,
            ),
            Action::Run(
                "cloudFavorites.edit",
                json!({
                    "folderId": 2002,
                    "title": "Folder B",
                    "intro": "Updated Intro",
                    "isPrivate": true,
                    "isDefault": false,
                    "ownership": "created",
                }),
            )
        );
        // A6: EditCloudFolder & DeleteCloudFolder reject missing, default, and collected folders.
        for bad_id in ["9999", "1001"] {
            assert_eq!(
                resolve_favorites_action(
                    &FavoritesActionOp::EditCloudFolder {
                        folder_id: bad_id.into(),
                        title: Some("Hack".into()),
                        intro: None,
                        is_private: None,
                    },
                    &vm,
                    &picker_route,
                    &picker_page,
                    false,
                    true,
                ),
                Action::None,
                "A6: EditCloudFolder must reject missing/default folder {bad_id}"
            );
            assert_eq!(
                resolve_favorites_action(
                    &FavoritesActionOp::DeleteCloudFolder {
                        folder_id: bad_id.into(),
                    },
                    &vm,
                    &picker_route,
                    &picker_page,
                    false,
                    true,
                ),
                Action::None,
                "A6: DeleteCloudFolder must reject missing/default folder {bad_id}"
            );
        }
        let mut collected_page = picker_page.clone();
        collected_page.extra["folders"]
            .as_array_mut()
            .unwrap()
            .push(json!({
                "id": 3003,
                "title": "Subscribed",
                "intro": "",
                "isDefault": false,
                "isPrivate": false,
                "ownership": "collected"
            }));
        assert_eq!(
            resolve_favorites_action(
                &FavoritesActionOp::EditCloudFolder {
                    folder_id: "3003".into(),
                    title: Some("Hack".into()),
                    intro: None,
                    is_private: None,
                },
                &vm,
                &picker_route,
                &collected_page,
                false,
                true,
            ),
            Action::None
        );
        assert_eq!(
            resolve_favorites_action(
                &FavoritesActionOp::DeleteCloudFolder {
                    folder_id: "3003".into(),
                },
                &vm,
                &picker_route,
                &collected_page,
                false,
                true,
            ),
            Action::None
        );
        assert_eq!(
            resolve_favorites_action(
                &FavoritesActionOp::OrganizeTransfer {
                    target_folder_id: "2002".into(),
                    mode: "move",
                },
                &vm,
                &picker_route,
                &picker_page,
                false,
                true,
            ),
            Action::Run(
                "cloudFavorites.moveResources",
                json!({ "srcFolderId": 1000, "targetFolderId": 2002, "aids": [77] }),
            )
        );
        assert_eq!(
            resolve_favorites_action(
                &FavoritesActionOp::SetPgcFollowStatus {
                    season_id: 99,
                    status: 2,
                },
                &vm,
                &picker_route,
                &picker_page,
                false,
                true,
            ),
            Action::Run(
                "pgc.followStatusUpdate",
                json!({ "seasonId": 99, "status": 2 }),
            )
        );
        assert_eq!(
            resolve_favorites_action(
                &FavoritesActionOp::UnfollowSeason { season_id: 99 },
                &vm,
                &picker_route,
                &picker_page,
                false,
                true,
            ),
            Action::Run("pgc.follow", json!({ "seasonId": 99, "follow": false }))
        );
    }

    #[test]
    fn timeline_projection_preserves_all_raw_days_without_window_slicing() {
        let vm = test_program();
        let mut media = MediaImageStore::new();
        let mut days = Vec::new();
        for idx in 1..=10 {
            days.push(json!({
                "date": format!("05-{idx:02}"),
                "dayOfWeek": ((idx - 1) % 7) + 1,
                "isToday": idx == 5,
                "episodes": [{ "title": format!("Ep {idx}"), "pubTime": "18:00" }]
            }));
        }
        let mut page = Page::default();
        page.extra = json!({
            "days": days,
            "_library": { "index": 4 }
        });
        let route = Route::new("favorites", json!({ "tab": "timeline", "timelineType": 4 }));
        let proj = favorites_projection(&vm, &route, &page, false, false, false, 0.0, &mut media);
        assert_eq!(proj["mode"], "timeline");
        assert_eq!(proj["timeline"]["timelineType"], 4);
        assert_eq!(proj["timeline"]["selectedDate"], "05-05");
        let out_days = proj["timeline"]["days"].as_array().unwrap();
        assert_eq!(out_days.len(), 10);
        assert_eq!(out_days[4]["isToday"], true);
        assert_eq!(out_days[4]["episodeCount"], 1);
    }
}
