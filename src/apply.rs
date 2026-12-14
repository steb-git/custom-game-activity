//! Showing a change on the profile right away, by switching the status for a
//! moment and back.

use crate::{
   MANUAL_APPLY,
   banners::{
      announce_applied,
      banner,
   },
   menu::refresh_page,
   presence::out_of_date,
   proto::{
      BadProto,
      from_base64,
      proto_path,
      status_setting,
      to_base64,
   },
   state::{
      field,
      read,
      save,
      with,
   },
   strings::quote,
   sunbird::plugin::{
      discord::{
         RequestError,
         get as api_get,
      },
      discord_write::{
         Write as ApiWrite,
         WriteMethod,
         send as api_send,
      },
      host::{
         current_user,
         now,
         sleep,
      },
      json::Value,
      log::{
         Level,
         write,
      },
      storage,
   },
};

// Discord sends a presence update (which `rewrite` changes) only when
// something in it changes, like the status. So to show a change right away,
// the status is switched in the account's settings for a moment and back:
// Discord answers each switch with an update. While that runs, this client's
// updates keep the status friends saw before (`keep_status`), so here only
// the game changes. The setting is the account's, though: its other signed-in
// devices may show the temporary status for that moment.
//
// Thanks to @viniwalkersp (on Discord) for the idea of switching the status
// for the user instead of asking them to set Idle.

/// The account's `PreloadedUserSettings`.
const SETTINGS_PATH: &str = "/users/@me/settings-proto/1";
/// How long a burst of changes is waited out before they're applied.
const APPLY_PAUSE_MS: u32 = 700;
/// How long Discord gets to send its update after a status switch.
const SWITCH_WAIT_MS: u64 = 4000;
/// The waits before trying a failed switch again: three tries in all.
const RETRY_MS: [u32; 2] = [2000, 5000];
/// The waits before trying the switch back again, unless Discord asks for
/// longer.
const RESTORE_RETRY_MS: [u32; 5] = [1000, 3000, 5000, 10_000, 20_000];
/// The longest wait Discord's rate limit gets before a try is given up.
const MAX_WAIT_MS: u32 = 60_000;
/// The least time between two status switches.
const SWITCH_GAP_MS: u64 = 3000;
/// The most switches one apply makes: changes made while one runs get the
/// next, and failed tries count too.
const MAX_ROUNDS: usize = 6;
/// Added to the wait Discord asks for when it rate limits.
const RATE_MARGIN_MS: u32 = 500;
/// The longest a switch keeps friends seeing the old status, even while the
/// switch back is still being retried.
pub const HOLD_MAX_MS: u64 = 15_000;
/// Storage key (then `:` and the account's ID) of a switch that may not be
/// switched back yet: `{"chosen": …, "temp": …, "at": …}`. It stays until the
/// account is known to be off the temporary status, so a switch back that
/// failed, or one Discord or the plugin stopped half way, is finished later (by
/// the next switch, or right after the next start).
pub const PENDING_SWITCH_KEY: &str = "pendingSwitch";
/// How often a waiting apply looks whether the running one has ended.
const BUSY_POLL_MS: u32 = 200;
/// How often a switch looks whether Discord has sent its update.
const FRAME_POLL_MS: u32 = 100;
/// How long recovery waits while Discord has no session to ask with yet
/// (before its own first request).
const NOT_READY_RETRY_MS: u32 = 15_000;
/// How old an unfinished switch's note may get before it's dropped.
const PENDING_MAX_MS: u64 = 10 * 60 * 1000;
/// How often recovery at start tries before leaving it to the next switch.
const RECOVER_TRIES: u32 = 8;
/// The statuses Discord's settings know.
const STATUSES: [&str; 4] = ["online", "idle", "dnd", "invisible"];

/// What a running status switch keeps friends seeing.
pub struct Hold {
   /// The update whose status, `since` and `afk` go out in place of the
   /// client's.
   pub d:        String,
   /// The statuses the client may send while the switch runs, until the
   /// user picks one: the chosen, the shown and the temporary one.
   pub expected: [String; 3],
   /// The statuses the switch wrote (or is writing).
   pub ours:     Vec<String>,
   /// When the hold lapses (`now()`, ms): [`HOLD_MAX_MS`] after the last
   /// write.
   pub until:    u64,
}

/// Shows the latest changes on the profile, once they stop coming. A switch
/// that fails is tried again after [`RETRY_MS`], or after as long as Discord
/// asks when it rate limits (429); if every try fails, the user is told how
/// to do it by hand, and the next change tries again.
pub async fn apply_now() {
   let Some(generation) = with(|state| {
      state.apply_gen += 1;
      state.apply_gen
   }) else {
      return;
   };
   sleep(APPLY_PAUSE_MS).await;
   // The newest request waits for a running apply (or recovery) to end,
   // rather than counting on it to catch this change.
   loop {
      let turn = with(|state| {
         if state.apply_gen != generation {
            Some(false)
         } else if state.applying {
            None
         } else {
            state.applying = true;
            Some(true)
         }
      });
      match turn {
         Some(Some(true)) => break,
         Some(None) => sleep(BUSY_POLL_MS).await,
         _ => return,
      }
   }
   // Nothing to show: no "Applying…" flash, just the "applied" banner a
   // change may be waiting for (and a failure's message cleared, as the
   // profile is right now).
   if !out_of_date() {
      let redraw = with(|state| {
         state.applying = false;
         state.apply_error.take().is_some() || state.announce
      })
      .unwrap_or(false);
      announce_applied();
      if redraw {
         refresh_page();
      }
      return;
   }
   with(|state| state.apply_error = None);
   refresh_page();
   let mut failures = 0;
   let mut ended = false;
   // Changes made while a switch runs are caught by the next round.
   for _ in 0..MAX_ROUNDS {
      if !out_of_date() {
         ended = true;
         break;
      }
      match switch_status().await {
         Switch::Done => failures = 0,
         Switch::Skipped => {
            ended = true;
            break;
         },
         Switch::Stuck { status, failure } => {
            ended = true;
            with(|state| {
               state.announce = false;
               state.apply_error = Some(failure);
            });
            banner(
               "Status not switched back",
               &format!(
                  "Couldn't switch your status back to {}. Please set it again.",
                  status_name(&status)
               ),
               None,
            );
            break;
         },
         Switch::Failed {
            failure,
            retry_after,
         } => {
            write(
               Level::Warn,
               &format!("apply try {} failed: {}", failures + 1, failure.reason),
            );
            let wait = RETRY_MS
               .get(failures)
               .map(|&wait| retry_after.map_or(wait, |asked| wait.max(asked + RATE_MARGIN_MS)))
               .filter(|&wait| wait <= MAX_WAIT_MS);
            let Some(wait) = wait else {
               not_shown(failure);
               ended = true;
               break;
            };
            failures += 1;
            sleep(wait).await;
         },
      }
   }
   // Out of rounds while still out of date, and no newer request waiting
   // to take over.
   if !ended && with(|state| state.apply_gen == generation).unwrap_or(false) && out_of_date() {
      not_shown(Failure {
         code:   "Not shown".to_owned(),
         reason: "Discord didn't show the change after several tries (Not shown)".to_owned(),
      });
   }
   with(|state| state.applying = false);
   announce_applied();
   refresh_page();
}

/// Tells the user a change didn't show, and how to show it by hand.
fn not_shown(failure: Failure) {
   with(|state| {
      state.announce = false;
      state.apply_error = Some(failure);
   });
   banner(
      "Change not shown yet",
      &format!("{MANUAL_APPLY} The next change tries again by itself."),
      None,
   );
}

/// Why a change couldn't be shown: a code short enough for the Status
/// Details row ("HTTP 429", "No network", "No reply"), and a few words for the
/// card's timer line and the log.
#[derive(Clone)]
pub struct Failure {
   pub code:   String,
   pub reason: String,
}

/// A Discord request that failed: its short code (for the Status Details
/// row), what that means (for the card), and how long Discord asked to wait
/// before the next one (429).
struct ApiError {
   code:   String,
   why:    &'static str,
   wait:   Option<u32>,
   /// The request may have reached Discord anyway (no answer, or a server
   /// error).
   unsure: bool,
}

impl ApiError {
   /// From an answer with an error status.
   #[expect(
      clippy::cast_possible_truncation,
      clippy::cast_sign_loss,
      reason = "clamped to 0..=MAX_WAIT_MS first"
   )]
   fn answer(status: u16, body: &str) -> Self {
      let why = match status {
         401 => "not signed in",
         403 => "not allowed",
         404 => "settings not found",
         429 => "rate limited, try again later",
         500.. => "Discord's servers had a problem",
         _ => "Discord refused the request",
      };
      // `retry_after` is in seconds, with a fraction.
      let wait = (status == 429).then(|| {
         let seconds = Value::parse(body)
            .and_then(|body| body.get("retry_after"))
            .and_then(|value| value.number())
            .unwrap_or(5.0);
         (seconds * 1000.0).clamp(0.0, f64::from(MAX_WAIT_MS)).ceil() as u32
      });
      Self {
         code: format!("HTTP {status}"),
         why,
         wait,
         unsure: status >= 500,
      }
   }

   /// From a request that got no answer.
   fn unsent(err: RequestError) -> Self {
      let unsure = matches!(err, RequestError::Network);
      let (code, why) = match err {
         RequestError::NoSessionYet => ("No session", "Discord isn't connected yet"),
         RequestError::BadPath => ("Bad path", "the plugin asked for a wrong address"),
         RequestError::Network => ("No network", "couldn't reach Discord"),
      };
      Self {
         code: code.to_owned(),
         why,
         wait: None,
         unsure,
      }
   }

   /// Settings the plugin can't read.
   fn bad_settings() -> Self {
      Self {
         code:   "Bad settings".to_owned(),
         why:    "couldn't read your settings",
         wait:   None,
         unsure: false,
      }
   }

   /// While doing `what`, like "switching status".
   fn failure(&self, what: &str) -> Failure {
      Failure {
         code:   self.code.clone(),
         reason: format!("{what}: {} ({})", self.why, self.code),
      }
   }
}

/// How a status switch went.
enum Switch {
   Done,
   /// Nothing to do: the user is invisible (nobody sees their activities,
   /// and going visible sends an update anyway).
   Skipped,
   /// Worth trying again, after `retry_after` ms if Discord asked for a wait.
   Failed {
      failure:     Failure,
      retry_after: Option<u32>,
   },
   /// The status couldn't be switched back to `status`.
   Stuck {
      status:  String,
      failure: Failure,
   },
}

impl Switch {
   /// A try that failed while doing `what`, like "switching status".
   fn failed(err: &ApiError, what: &str) -> Self {
      Self::Failed {
         failure:     err.failure(what),
         retry_after: err.wait,
      }
   }
}

/// Waits until the client has sent more than `seen` presence updates.
async fn update_after(seen: u64) -> bool {
   let start = now();
   while now().saturating_sub(start) < SWITCH_WAIT_MS {
      if with(|state| state.frames > seen).unwrap_or(true) {
         return true;
      }
      sleep(FRAME_POLL_MS).await;
   }
   false
}

/// Switches the status for a moment and back, so Discord sends a fresh
/// presence update. Switches are kept [`SWITCH_GAP_MS`] apart, so a burst
/// of changes doesn't run into Discord's rate limit. A switch an earlier one
/// left unfinished is finished first.
async fn switch_status() -> Switch {
   let since = now().saturating_sub(with(|state| state.last_switch).unwrap_or(0));
   if let Some(left) = SWITCH_GAP_MS
      .checked_sub(since)
      .and_then(|left| u32::try_from(left).ok())
   {
      sleep(left).await;
   }
   if let Some(not_yet) = account_unknown() {
      return not_yet;
   }
   let seen = with(|state| state.frames).unwrap_or(0);
   match settle_pending().await {
      Err(err) => return Switch::failed(&err, "switching back"),
      // Putting the status back made Discord send a fresh update with the
      // game: that's this round's switch.
      Ok(true) => {
         update_after(seen).await;
         with(|state| state.last_switch = now());
         return Switch::Done;
      },
      Ok(false) => {},
   }
   let chosen = match chosen_status().await {
      Ok(status) => status,
      Err(err) => return Switch::failed(&err, "reading your status"),
   };
   if chosen == "invisible" {
      return Switch::Skipped;
   }
   let Some((mut hold, seen)) = with(|state| (state.client_d.clone(), state.frames)) else {
      return Switch::Skipped;
   };
   if hold.is_empty() {
      hold = format!(r#"{{"status":{},"since":0,"afk":false}}"#, quote(&chosen));
   }
   let shown = Value::parse(&hold)
      .and_then(|d| d.get("status"))
      .and_then(|status| status.text())
      .unwrap_or_else(|| chosen.clone());
   // A status that differs from both the chosen and the shown one (they
   // differ when Discord set Idle because the user is away).
   let Some(temp) = ["idle", "dnd", "online"]
      .into_iter()
      .find(|status| *status != chosen && *status != shown)
   else {
      return Switch::Skipped;
   };

   with(|state| {
      state.hold = Some(Hold {
         d:        hold,
         expected: [chosen.clone(), shown, temp.to_owned()],
         ours:     vec![temp.to_owned()],
         until:    now() + HOLD_MAX_MS,
      });
      state.picked = None;
   });
   save_pending(&chosen, temp);
   let switched = set_status(temp).await;
   with(|state| state.writing(temp));
   let (answered, unsure) = match switched {
      Ok(()) => (update_after(seen).await, false),
      // The answer got lost, so the switch may have gone through: give it
      // time to show, then look.
      Err(err) if err.unsure => {
         update_after(seen).await;
         (false, true)
      },
      Err(err) => {
         end_switch(true);
         return Switch::failed(&err, "switching status");
      },
   };
   let restored = put_back(&chosen, temp, unsure).await;
   // A switch back that failed stays pending, to be finished later.
   end_switch(restored.is_ok());

   match restored {
      Err((status, err)) => {
         let failure = err.failure("switching back");
         write(Level::Warn, &failure.reason);
         return Switch::Stuck { status, failure };
      },
      Ok(None) => {
         // The user's own status change sent an update with the game too.
         write(
            Level::Info,
            "status changed during the switch; left as it is",
         );
         return Switch::Done;
      },
      Ok(Some(_)) => {},
   }
   if !answered {
      return Switch::Failed {
         failure:     Failure {
            code:   "No reply".to_owned(),
            reason: "switching status: Discord sent no update (No reply)".to_owned(),
         },
         retry_after: None,
      };
   }
   write(
      Level::Info,
      &format!("applied ({chosen} → {temp} → {chosen})"),
   );
   Switch::Done
}

/// A failed try while the account isn't known. The note of an unfinished
/// switch is kept per account, so no switch is made before then (Discord
/// isn't connected yet anyway).
fn account_unknown() -> Option<Switch> {
   current_user().is_none().then(|| {
      Switch::failed(
         &ApiError::unsent(RequestError::NoSessionYet),
         "switching status",
      )
   })
}

/// Ends a switch: friends see the client's own status again. `settled`: the
/// account is known to be off the temporary status, so nothing is left to
/// put back.
fn end_switch(settled: bool) {
   with(|state| {
      state.hold = None;
      state.last_switch = now();
   });
   if settled && let Some(key) = pending_key() {
      storage::delete(&key);
   }
}

/// Storage key of the signed-in account's unfinished switch; none while the
/// account isn't known, as a note no account owns would never be finished.
fn pending_key() -> Option<String> {
   current_user().map(|id| format!("{PENDING_SWITCH_KEY}:{id}"))
}

/// Notes that the account may be on `temp` and should go back to `chosen`.
fn save_pending(chosen: &str, temp: &str) {
   let Some(key) = pending_key() else {
      return;
   };
   save(
      &key,
      &format!(
         r#"{{"chosen":{},"temp":{},"at":{}}}"#,
         quote(chosen),
         quote(temp),
         now()
      ),
   );
}

/// Finishes a switch of this account that wasn't switched back: if the
/// account still has the temporary status, the one to go back to is set
/// (`Ok(true)`). A note older than [`PENDING_MAX_MS`] is dropped, as the
/// user may have picked that status themselves since.
async fn settle_pending() -> Result<bool, ApiError> {
   let Some(key) = pending_key() else {
      return Ok(false);
   };
   let Some(pending) = read(&key) else {
      return Ok(false);
   };
   let (chosen, temp) = (field(&pending, "chosen"), field(&pending, "temp"));
   let at = pending.get("at").and_then(|at| at.unsigned()).unwrap_or(0);
   let fresh = now().saturating_sub(at) < PENDING_MAX_MS;
   let wrote = fresh && STATUSES.contains(&chosen.as_str()) && chosen_status().await? == temp;
   if wrote {
      set_status(&chosen).await?;
      write(
         Level::Info,
         &format!("put the status back to {chosen} after an unfinished switch"),
      );
   }
   storage::delete(&key);
   Ok(wrote)
}

/// Switches back after a switch to `temp` (see [`switch_back`]), then waits
/// for the update that brings. A status the user picks during that wait is
/// looked at too.
async fn put_back(
   chosen: &str,
   temp: &str,
   check: bool,
) -> Result<Option<String>, (String, ApiError)> {
   let mut check = check;
   loop {
      let seen = with(|state| state.frames).unwrap_or(0);
      let restored = switch_back(chosen, temp, check).await;
      if matches!(restored, Ok(Some(_))) {
         update_after(seen).await;
      }
      let picked = with(|state| state.picked.clone()).flatten();
      if let (Ok(Some(set)), Some(pick)) = (&restored, &picked)
         && set != pick
      {
         check = true;
         continue;
      }
      return restored;
   }
}

/// Puts the status back to `chosen` after a switch to `temp`; `Ok` with the
/// status the account was left on, or `Ok(None)` when the user changed it
/// themselves and it was left alone. A status the user picks meanwhile
/// wins. One picked in this Discord shows in its updates (`picked`): then
/// `chosen` isn't written any more, and a status the plugin wrote is
/// replaced with the pick, in case it landed after the pick. One picked on
/// another device is caught by reading the status before each retry; `check`
/// reads it before the first try too (the first try normally follows the
/// read before the switch by a few seconds). Retries wait
/// [`RESTORE_RETRY_MS`], or as long as Discord asks when it rate limits;
/// when they run out, the error comes with the status that was meant to be
/// set.
///
/// The settings carry no sign of who set a status, so a pick that equals a
/// status the plugin wrote (the temporary one, or `chosen` once the switch
/// back went out) can't be told apart from it.
async fn switch_back(
   chosen: &str,
   temp: &str,
   check: bool,
) -> Result<Option<String>, (String, ApiError)> {
   let mut waits = RESTORE_RETRY_MS.into_iter();
   let mut check = check;
   let mut noted = chosen.to_owned();
   loop {
      let pick = with(|state| state.picked.clone()).flatten();
      let target = pick.clone().unwrap_or_else(|| chosen.to_owned());
      if target != noted {
         save_pending(&target, temp);
         noted.clone_from(&target);
      }
      let err = 'attempt: {
         if check || pick.is_some() {
            match chosen_status().await {
               Ok(now) if now == target => return Ok(Some(target)),
               Ok(now) => {
                  let ours = with(|state| {
                     state
                        .hold
                        .as_ref()
                        .is_some_and(|hold| hold.ours.contains(&now))
                  })
                  .unwrap_or(false);
                  // Changed on another device, or by the user after a pick.
                  if now != temp && !ours {
                     return Ok(None);
                  }
               },
               Err(err) => break 'attempt err,
            }
         }
         with(|state| state.writing(&target));
         let written = set_status(&target).await;
         with(|state| state.writing(&target));
         match written {
            Ok(()) => return Ok(Some(target)),
            Err(err) => err,
         }
      };
      let Some(wait) = waits.next() else {
         return Err((target, err));
      };
      sleep(err.wait.map_or(wait, |asked| asked + RATE_MARGIN_MS)).await;
      check = true;
   }
}

/// Right after start: finishes a switch that Discord or the plugin stopped
/// half way, taking turns with applies. Waits while Discord has no session
/// (or account) yet; after [`RECOVER_TRIES`], the next switch finishes it.
pub async fn recover_switch() {
   // Older versions saved the note under the bare key when the account
   // wasn't known yet. Whose it was can't be told, so it's dropped.
   storage::delete(PENDING_SWITCH_KEY);
   for _ in 0..RECOVER_TRIES {
      let Some(key) = pending_key() else {
         sleep(NOT_READY_RETRY_MS).await;
         continue;
      };
      if read(&key).is_none() {
         return;
      }
      loop {
         match with(|state| !std::mem::replace(&mut state.applying, true)) {
            Some(true) => break,
            Some(false) => sleep(BUSY_POLL_MS).await,
            None => return,
         }
      }
      let settled = settle_pending().await;
      with(|state| state.applying = false);
      let wait = match settled {
         Ok(_) => return,
         Err(err) => {
            write(
               Level::Warn,
               &err.failure("finishing an unfinished switch").reason,
            );
            err.wait
               .map_or(NOT_READY_RETRY_MS, |asked| asked + RATE_MARGIN_MS)
         },
      };
      sleep(wait).await;
   }
}

fn status_name(status: &str) -> &str {
   match status {
      "online" => "Online",
      "idle" => "Idle",
      "dnd" => "Do Not Disturb",
      other => other,
   }
}

/// The status picked in Discord (online, idle, dnd or invisible).
async fn chosen_status() -> Result<String, ApiError> {
   let response = api_get(SETTINGS_PATH.to_owned())
      .await
      .map_err(ApiError::unsent)?;
   if response.status >= 400 {
      return Err(ApiError::answer(response.status, &response.body));
   }
   let proto = Value::parse(&response.body)
      .and_then(|body| body.get("settings"))
      .and_then(|settings| settings.text())
      .and_then(|text| from_base64(&text))
      .ok_or_else(ApiError::bad_settings)?;
   // status (11) → status (1) → value (1); left out, it's online. Settings
   // that can't be read are an error, not online: the switch back would
   // otherwise set an Idle or Do Not Disturb user to Online.
   let text = proto_path(&proto, &[11, 1, 1]).map_err(|BadProto| ApiError::bad_settings())?;
   let status = match text {
      None | Some(b"") => "online",
      Some(text) => std::str::from_utf8(text).map_err(|_| ApiError::bad_settings())?,
   };
   if STATUSES.contains(&status) {
      Ok(status.to_owned())
   } else {
      Err(ApiError::bad_settings())
   }
}

/// Sets the status in the account's settings, which every Discord the
/// account is signed in to follows.
async fn set_status(status: &str) -> Result<(), ApiError> {
   let proto = status_setting(status);

   let response = api_send(ApiWrite {
      method: WriteMethod::Patch,
      path:   SETTINGS_PATH.to_owned(),
      body:   Some(format!(r#"{{"settings":{}}}"#, quote(&to_base64(&proto)))),
   })
   .await
   .map_err(ApiError::unsent)?;
   if response.status >= 400 {
      return Err(ApiError::answer(response.status, &response.body));
   }
   Ok(())
}
