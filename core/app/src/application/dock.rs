// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Dock arrangement, toolbox and key handlers.

use super::Application;
use crate::command::Command;
use crate::input::KeyPress;
use crate::keymap;
use crate::layout;
use crate::topics::Rejection;
use crate::workspace::{self, Workspace};

impl Application {
    pub(super) fn key(&mut self, pressed: &KeyPress) {
        let command = self
            .active
            .and_then(|document| keymap::command(pressed, document))
            .or_else(|| {
                let tool = self.toolbox.chosen_by(pressed)?;
                Some(Command::ToolSelect { tool })
            });
        let Some(command) = command else {
            return;
        };
        let id = command.id();
        if let Err(rejection) = self.command(command) {
            log::error!("a key sent `{id}`, which was turned down: {rejection:?}");
        }
    }

    pub(super) fn arrange(
        &mut self,
        change: impl FnOnce(&mut Workspace) -> Result<(), Rejection>,
    ) -> Result<(), Rejection> {
        change(&mut self.workspace)?;
        self.publish_layout();
        self.save_workspace();
        Ok(())
    }

    fn save_workspace(&mut self) {
        match workspace::file::write(&self.workspace, &mut self.places) {
            Ok(()) => {
                let save = self.places_saver.save(&self.places, &self.store);
                self.write(save);
            }
            Err(detail) => self.not_saved(detail),
        }
        workspace::file::write_sizes(&self.workspace, &mut self.state);
        let save = self.state_saver.save(&self.state, &self.store);
        self.write(save);
    }

    pub(super) fn change_dock(
        &mut self,
        change: impl FnOnce(&mut Workspace) -> Result<(), Rejection>,
    ) -> Result<(), Rejection> {
        self.arrange(change)?;
        self.publish_menu();
        Ok(())
    }

    pub(super) fn publish_tools(&self) {
        self.board.publish_tools(self.toolbox.state(&self.catalog));
    }

    pub(super) fn publish_layout(&self) {
        self.board.publish_layout(layout::desktop(
            &self.workspace,
            self.direction,
            &self.catalog,
        ));
    }
}
