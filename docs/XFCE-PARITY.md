# XFCE parity: what "behaves like real XFCE on Wayland" means here

The owner's rule: nothing invented. Each line is an observable behaviour, the protocol rule it comes from, and the test that keeps it true.

| Behaviour | Rule | Test |
|---|---|---|
| xfdesktop paints its own wallpaper | layer-shell background layer; libxfce4windowing needs the workspace group to enter every `wl_output` the client holds | `workspaces.rs` the_workspace_group_enters_every_output_object_of_the_client; device: cold start screenshot |
| Right-click on the desktop opens xfdesktop's menu | pointer focus follows the scene (surface under a stationary pointer gets `enter`), `xdg_popup` from a layer surface | `pointer.rs` a_surface_mapping_under_a_stationary_pointer_gets_the_focus; device: two-finger tap |
| Changing the wallpaper in Desktop Settings changes the desktop | xfdesktop keys settings by connector name, the dialog by model: both are `TWL-1` | `globals.rs` the_output_model_equals_its_connector_name |
| A tap outside an open menu closes it | xdg-shell popup grab: input outside the popup dismisses it (touch included) | `popups.rs` a_touch_outside_a_grabbed_popup_dismisses_it_and_a_touch_inside_does_not |
| A tap on a window focuses and raises it | click-to-focus, for `wl_touch` clients too | `windows.rs` a_touch_on_a_window_focuses_and_raises_it |
| New windows are centred, then cascade, never leave the usable area | xfwm4 / mutter placement | `windows.rs` new_windows_are_centred_then_cascade_and_never_leave_the_usable_area |
| Dragging a maximized window's title restores and moves it | xfwm4 / mutter / labwc | `windows.rs` dragging_the_title_of_a_maximized_window_restores_and_moves_it |
| No wallpaper, menu, tiling or layout switch of our own | owner's rule | `scripts/test.sh` guard (grep) |
| Floating button: only the chosen entries (keyboard, touch mode, keys) plus Settings and Close | owner's rule | Kotlin host tests (`SettingsModelTest`), device check |

Not part of parity (Android specifics): the floating button, the display / orientation / picture-in-picture settings, the soft keyboard.
