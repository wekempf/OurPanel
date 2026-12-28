use super::{Item, Period, View, ical};
use crate::{adapters::sqlite::events::Resource, decorations::Art};
impl View {
    pub(crate) fn add_local(&mut self, period: &Period, entries: Vec<Resource>) {
        let Some(window) = period.window() else {
            return;
        };
        let mut bytes = 0;
        for entry in entries {
            let read = ical::normalize(&entry.data, &window);
            if read.incomplete {
                self.status = "incomplete".into();
            }
            for event in read.events {
                bytes += event.title.len() + event.description.len() + event.location.len();
                if self.events.len() >= 4096 || bytes > 2 * 1024 * 1024 {
                    self.status = "incomplete".into();
                    return;
                }
                let mut item = Item::project(event, &entry.calendar);
                item.calendar = Some(entry.calendar.clone());
                item.version = Some(entry.version.clone());
                if let Some(icon) = item
                    .occurrence
                    .as_ref()
                    .and_then(|key| entry.icons.get(key))
                    .or_else(|| entry.icons.get("series"))
                {
                    item.artwork = Some(Art {
                        icon: Some(icon.clone()),
                        theme: None,
                    });
                }
                self.events.push(item);
            }
        }
    }
}
