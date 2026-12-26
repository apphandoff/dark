# Decisions driven by live failures

## P-034 · Use contact to decide when a repaint is useful

Carry the final click position alongside the native pre-contact image. Replace the first change anywhere rule for clicks with a check that the changed area reaches or spans the existing contact neighborhood, keeping broad transitions and the existing bounded fallback. A distant focus outline alone can no longer end the wait early, and a direct change needs no fixed settling delay.

## P-038 · Keep decision pixels stable under backpressure

Keep the first full JPEG as the decision image and generate a smaller copy only for an over-budget periodic upload. The local frame and unchanged-screen comparison use the full JPEG even if a slow write cut the stream budget. This removes repeated scaling from the decision path and prevents a change of background video quality from masquerading as new desktop content.

## P-038 · Bound the write by the oldest audio waiting for it

Keep a single WebSocket writer and replace the unconditional 180 ms result cutoff with a 700 ms ceiling shortened by the capture time of the oldest waiting audio chunk. Raising every timeout would strand corrections, so hold that chunk at the head of the queue and reserve 90 ms of its 360 ms budget for audio upload. A silent result can no longer expire on a nonexistent audio deadline, and an interrupted write ends the connection without retransmission.

## P-035 · Wake the drag on the next observation

Keep the timestamped trail and the existing Windows capture notification. If the grip cannot authorize movement, wait for that notification or the existing cancellation and expiry boundaries, then check ownership and pixels again. This removes the fixed 3 ms polling sleep after a frame arrives and leaves the actual object and release checks in charge.

## P-003 · One decision per visual dependency

Make an ordered input batch the default and reserve independent clicks for unrelated targets. Keep the latest result with the view, tell the model to group everything it already knows, and remove the extra capture wait on a rejected batch when a current newer frame is available. Steps inside one accepted batch never wait for a cloud decision between them, unlike a queue of single calls, but the model must still choose that batch and the app must still show the effect.

## P-037 · Measure the fixed part

Keep the typed hand schema and remove redundant descriptions from setup instead of weakening image detail. Count every usage record, including the record that follows a final display, before closing the isolated text trial. Missing final usage must leave an explicit incomplete trace so it can never qualify as budget proof.

## P-037 · Keep the current decision self-contained

Use a short server sliding window and carry the active user request and latest receipt with the current full-resolution image. Replace the default 80% trigger, duplicate view fields and periodic uploads of identical pixels with explicit compression and one copy of the changing evidence. Unlike lowering image quality, this lets the server discard earlier user turns without losing the latest decision inputs, though it cannot eliminate any fixed service overhead.

## P-036 · Keep a receiver ready

Reserve one blocking worker at session startup. Dispatch work over a single-slot channel and return results to the existing session loop. An occupied slot triggers a request for a fresh view. Recheck authority in the worker and keep checking during movement. Closing the session closes the channel. No input backlog, blocking on the WebSocket thread or new worker launch for each decision.

## P-036 and P-026 · Keep the match through dispatch

Bind independent click targets once when ordering them. Pass the identity to the worker, resolve against the latest complete observation just before input and return a loss if the tracked feature went stale, disappeared or left the window. An independent batch may continue. Stop an ordered sequence on a lost prerequisite. An untracked static point is still valid. During observed motion a stalled capture pool gets one refresh attempt without holding up the hand. Associate new frames outside the shared lock so the hand can read the latest published frame throughout matching.

Buffer per-step diagnostics until the turn ends. Keep errors and the final trace flush on the normal shutdown path. During the first millisecond of a delayed native pointer update, yield and recheck the actual location before sleeping. Never take the deadline as permission to press at the wrong location.

## P-036 · Immediate positioning for an unheld pointer

For an untimed point, send the resolved target directly through the existing input route. Keep continuous sampling for requested motion, strokes, paths and held buttons. Remove the center hop, animated approach, redundant scoped hit queries and file opens from dispatch. Preserve live target binding, current request checks, input ownership, contact coordinates, coverage and takeover. Timestamp the complete incoming WebSocket message before JSON decoding. Read the same monotonic clock immediately after each successful native operation and keep first movement, first button down and release separate. Count only actual events. This measures the local client, excluding upstream generation, network transit, app response and scanout.

## P-035 and P-024 · Compare motion on the same clock

Keep the initial grip test and the final fresh destination test. Between them compare the visible grab against the recent timed path that the display could actually have shown. A sample following that path can authorize continued movement even if the latest tip is already farther ahead. Stop on stale evidence, an inconsistent object, a lost grip or no progress. Never release early. Use a shared motion clock across path segments. A processing stall cannot cause a long blind jump. Record engagement, time spent awaiting evidence, release error and actual held duration separately. When a tracked moving start has disappeared, returning to its old position can grab a different object. Skip it and report that loss.

## P-021 · Let late visual evidence reach a stalled decision once

If input was sent and no reply arrived, compare the latest streamed screen with the last decision view. Use only a newer frame from the same foreground and geometry when the image changed. Require no speech, pending work, unresolved delivery, partial reply or held control. Deliver that frame under a new ID once, without a generated instruction or a tool action. The trial budget still applies. An unchanged screen or an ended request cannot trigger another call.

## P-003, P-021 and P-033 · Keep decisions, final replies and diagnostics separate

Ask for a batch of all known gestures up to the next visual decision. A failed validation or denied key has no repaint to wait for. Take the precondition just before contact and measure real changes after input. Send the resulting view once. Keep standalone optional engineering feedback in diagnostics, with only the brief Feedback status visible. Silence all intermediate output. Accept a current display describing the visible result without demanding that it repeat itself. Buffer an ordinary answer only inside the request that received a delivered view. Publish it once after an uninterrupted completed response with no tool call. Never infer success from a timer, a sentence or an input receipt. Never dispatch a physical action from a reply.

## P-004 and P-028 · Bind the ID to the actual view

The initial ID used to be in the system instruction while later IDs appeared only in the asynchronous tool result. Put the same machine-readable view ID next to each image, including the first one. No hints, answers or new user goals. The local request still owns the one ID and late calls remain inert. Treat independent left clicks as a set. A duplicate of the exact same point adds no work and cannot cancel other valid contacts. Ordered clicks and double-clicks keep their own semantics.

## P-031 and P-032 · Make layout a physical operation

A tool described only as a drag implies following an object. Literal drawing must keep exact endpoints even when they lie over visible features. Expose a stroke from the chosen start to an endpoint or along intermediate points, with no tracking adjustment. It uses the same real button, movement and release as other drags. Gemini still has to select tools, compose the geometry and labels, look at the result and make any corrections. Give it a shorter description of those abilities and stop repeating the feedback invitation on every property. Check the same plain goal on an empty canvas. A refusal, pointer-only attempt, isolated mark or partial diagram is still a failure.

## P-028 · One opaque view ID

The service receives periodic video, tool acknowledgments and high-resolution views. Counting any two of them gives different numbers. Gemini echoed nine-digit request IDs correctly even when it guessed a wrong screen number in three AN games. Replace the pair with one opaque ID per decision view. Keep the speech generation, session, worker epoch, local frame number and revision inside Rust and in the trace. The ID is valid only for the active request's delivered view. A periodic video update does not authorize input. Retired IDs never get to change state. Check stale calls, held control, name selection and subsequent decisions after the change.

## P-023 · Separate route fitting from live displacement

Refitting a normal on the exact same frame could move a good waypoint. Keep the initial cross-sections. Only shift the hand by an observed change corroborated by the neighboring sections. Keep both endpoints fixed and ignore ambiguous sections or implausible width changes. Index eligible edges once per direction so weak edges do not launch a search. On eight previously recorded views this skipped work without moving any of 510 points. On [AM frame 11](results/complex-benchmark-1/am-current/live/11.jpg), the offline JPEG route replay with steering reduced the peak estimated centerline error from 44 to 6.3 px. The old posted route measured 22.9 px. These use different inputs and neither is a new live score.

## P-023 · Remove false corners

On the third AM route the first bend jumped from (147,489) to (168,488) then (180,500), reversing the tangent of a smooth band. Measure each cross-section along a normal derived from more than one segment on either side. Keep disconnected strips separate. When multiple strips qualify, retain the current point. Smooth only interior points between successive fits, with the original drag origin and destination fixed. Compare the route to the visible pixels and final object position.

## P-006, P-016 and P-026 · Track the intended point through changes of scale

A feature can change apparent size while staying the same color. Compare an equal-sized central region across scales. Retain a short motion history for unmatched features, without treating a missing feature as visible. Prefer active tracks, require a unique fresh match and discard ambiguous returns. For moving targets, use the visible footprint to disambiguate a slightly off-center aim. Initial contact delay is uncertain. For independent contacts only, prioritize targets whose movement is small relative to their radius to gather early timing evidence. Keep ordered gestures intact.

## P-024 · Verify actual motion at grip onset

Subtract any shift of the object before the first held sample when deciding whether motion followed the cursor. A grip can snap to the tip or change its appearance on press. A few pixels of static offset must not force a premature pause when the measured object moves in the requested direction. Use displacement along the requested segment and a bounded second sample. A feature that remains at its origin still fails verification.

## P-021 and P-028 · Match the service contract to what the hand accepts

Live can finish with a transcript even after correctly using the screen. Preserve and render that as a reply tied to the active request's current delivered view, separate from an evidence-bearing display. In a single text session end a completed reply as an unverified reply. Never infer task success or authorize input from narration. A refusal gets the same classification. Require the ticket on observe when the session already starts with an attached view. Leave the first audio observation argument-free. A missing pair on an empty read must not be treated as permission to issue input.

## P-030 · Show selection scope before overwriting

A selection of all content is a decision boundary. Return the live selected view before running destructive follow-up input in the same call. Never queue an automatic continuation. Make the scope of Select All and the obligation to preserve neighboring content explicit to the operator. A literal stroke and a focused text range are separate from an object drag. Keep the benchmark pixel-only. Verify the final time and venue, plus the original heading, budget and neighboring lines.

## P-029 · Let the operator specify a visual event

The service needs more time for a new decision than some visible cues last. Add a general mouse gesture for pressing at one point when a moving feature reaches a model-chosen visible landmark, then releasing at a second landmark. The model must choose the marker, both landmarks and the contact point from the same frame. Derive the feature, motion and region from ordinary clean pixels. Recheck each local sample, expire on ambiguity, owner change or deadline, and leave an immediate manual release independent of visual evidence. Do not infer a goal, parse a score or encode a layout. Compare timestamps against the actual app response.

## P-028 · Separate an impossible revision from retired authority

A past ticket, a new request, a takeover or a foreign generation gets no new authority. A future revision on the same active instruction cannot be used. Send a current observation so the operator can make a new decision instead of waiting for a silent response. Never replay that call.

## P-026 · Test the transport of the image itself

Changing the global media resolution left the result increments unchanged in AI. Acknowledge the action with a silent tool response containing the current ticket and physical receipt. Deliver only the new pixels as an image-only content turn on the same Live stream. There is still one human instruction. Keep both writes inside the same bounded interval and recheck current authority between them. Compare actual usage, ticket continuity and physical outcomes. Stop this experiment if Gemini cannot bind the result to the right decision.

## P-016 and P-026 · Separate the time of input from the time of visible change

Aim at a predicted contact surface using the last visible samples, but choose feedback only after the application has had a chance to paint. Record both sides of each disappearance. Apply the observed repaint interval to the last input, including direct input. A UI transition can be caught mid-layout. Give a previously still surface a bounded chance to settle, then return the most recent actual pixels. Keep periodic video and local capture running. Compare HUD counts and the state of a revealed menu against the image returned to the operator.

The initial image and subsequent results have different observed token allocations. First change only the session media resolution. Check the reported allocation and actual aim on the next turn. Keep timing and diagnostics out of the wire response when the model cannot use them to choose the next move.

## P-025, P-027 and P-009 · Respect the declared gesture

A drag has a start and a destination. Keep a distinct path only for strokes, modifiers and routing hints. A zero-length path followed immediately by an explicit drop in the same group already provides both endpoints. Preserve that pair. A release by itself must never move or wait. A timed hold retains its declared duration, even with a redundant release. Object feedback is necessary for verified transport. A selection or drawing stroke calls for exact travel. Do not require the background to move with the mouse.

## P-023 · Keep the guide when waypoints are present

On an explicitly guided route, preserve the destination and use intermediate points as soft evidence for ambiguous branches. Re-estimate the band center from fresh pixels ahead of the grip. A point carrying a modifier still requires the original exact path. The two successful AH crossings used only endpoints, so flexible waypoint support still needs a live exercise.

## P-024 · Grip continuity

Check the original appearance and commanded location when a feature loses its ID. Accept only one compatible match, then require actual displacement. Align a guided grip with the center of the selected distinct feature. Let initial motion stay inside a small fraction of its radius until there is enough displacement to test. A fresh drag after a partial attempt first releases the specific old button. A resumed move keeps the button down.

## P-024 · Make fresh motion a condition of advancing an object drag

Press, make a small initial motion, and look for the same feature advancing with the hand. Limit the lead over the measured feature while following the selected path. Let the object settle into contact range before automatic release. If tracking fails, stop the unexecuted path and return a fresh held view to Gemini. Drop the rest of the original batch. A user release or cancellation never waits for sight. Keep freehand, selection and manual holds distinct.

## P-023 · Follow the visible stroke between two chosen endpoints

Give the operator an opt-in guide for a drag along a visible line. Use opposite edge pairs to find a stroke center on the fresh unmodified image. Trace between the operator's endpoints with a preference for continuous central support. Preserve endpoints, explicit intermediate controls, modifiers, cancellation and the ordinary path when the guide is weak. Never decide which object to move, where to deliver it or which application is in view.

## P-021 and P-022 · Separate output from decisions

Return new images as asynchronous tool responses with immediate scheduling for active decisions. Acknowledge retired and completed work silently. Keep narration separate from feedback. Reset it on a new decision and account for actual output while waiting. Use the service's prompt counters between decisions to reserve headroom for the next trial response. If that headroom is gone, release input and mark the result incomplete.

## P-020 · Measure grip movement while the button is down

Read the already captured clean window samples during a stroke. Keep peak displacement of the original feature, the smallest proportion of similar grip pixels and the number of distinct motion frames. Compare with the post-action view from the same owner. A changing patch can indicate a transient effect but cannot certify contact. Leave the path and decision to the operator.

## P-019 · Let the operator describe a mismatch where it makes the next decision

Compare clean pixels at the actual grip before input and in the returned frame. Report continuity only while the same feature survives. Separate input dispatch from the visual outcome. Offer a one-line report with the next action so the model can explain what went wrong without giving up a move. Show only its actual words. A silent model stays silent in the log.

## P-018 · Make matching advisory

Use Gemini's coordinate when no single continuous track survives. Delete the second patch matcher, skipped-point branch, fixed displacement search and the hard stop on consecutive similar views. Follow a supplied drag path continuously. Only adjust a tracked final grip within one feature radius when the same object actually moved. Keep the request ticket, current task window, cancellation, uncertainty and exact input bounds. Score the missed points too.

## P-017 · Separate model reports and terminal replies

An optional one-line engineer report may accompany a call or arrive independently. Only those reports light the feedback indicator. Keep ordinary output transcripts separate in scoped trials with no playback. A model turn that ends with a transcript and no action or confirmation should be identified immediately rather than counted as transport silence.

## P-017 · Bind the next decision to the tool result

Test the service's blocking mode for actions and observations that require a result. Omit scheduling for these responses. Keep the socket reader, image producer, controls, speech and cancellation live. Display and optional feedback are asynchronous. Compare the six-second decision silences on the same tasks. A tool result must not be replayed to provoke a decision.

## P-012 · Window messages in scoped trials

The shared pointer was still being borrowed and returned between gestures. In an explicitly scoped window use client coordinates and send the mouse messages to the exact child under the SVG. Pin a held drag to that child, check the destination is still within scope and send release there. No desktop-pointer fallback. Keep hardware sample counts separate from window-message coordinates. The ordinary desktop route still shares Windows input. Keyboard downs require actual foreground ownership.

## P-016 · Measure delay on both sides of the Windows event

Use the tagged mouse hook to time the interval from the last aim calculation to Windows input. Track a pressed moving feature until its visible identity disappears or the short observation expires. After multiple observations, use the median last visible age before disappearance as an estimate of presentation delay. The estimate applies only within the current owner and request, only to moving clicks. Use it to choose a later feedback frame too. A disappearing feature may have gone behind another object, so never count that as task success. Compare against the visible outcome.

## P-006, P-009 and P-015 · Exercise the failure paths

An animated background can invalidate a static patch around a good grip. Preserve the grip offset on a stable feature with uninterrupted identity. For grouped clicks in a moving scene, decline ungrounded points. A timed movement between explicit down and release edges needs an actual movement duration. Use a new capture pool for the same window and device when an idle session produces no frame.

## P-006 · Move the correspondence work before the decision

Keep an immutable set of visual features with the exact image sent for a decision. On each local frame, find compact regions of contrast at several sizes and carry identity forward only through one-to-one matches that agree in appearance and motion. Resolve a chosen point against its original features, then look up that identity in the latest frame at each movement step. An absent or ambiguous match cannot confer permission to click a neighbour. Keep ordinary static precision and drag grip offsets. The pixels never select an action.

Delete the historical image queue and the per-contact replay. Replaying faster still accumulates patch drift and repeats work on each point. Measure frame acquisition, final aim, tagged Windows down and observed position separately. Extrapolate only over the measured time to input. A hook event does not prove when the app acted.

## P-003 and P-015 · Remove work between pixels and decision

Window-only capture excludes other windows at source, so remove hundreds of per-image cross-process hit tests previously needed to mask desktop tiles. Retain the foreground, dimensions, occlusion and input point checks on contact. When the compositor stops publishing, request a new frame from the same window pool on demand. Do not relabel an old frame or capture the desktop in a scoped run.

## P-003 · Remove the first round trip and redundant contact requests

Send the first scoped text instruction and its actual window frame together in one user turn. Bind that single fresh socket to a request generation before setup and revision zero. Keep the observe exchange on unbound audio turns, where a delayed old decision must not inherit a new request. An IMAGE entry, first selected coordinates, first app effect and elapsed time decide whether the approach worked.

Let Gemini supply multiple independent contacts as a flat list of x,y pairs from one bound image. Match each separately. An indistinct target before contact should skip that point without discarding other explicitly independent points. Do not retry uncertain contact, expand a list with inferred points, or continue on lost ownership, correction or a foreground change. Compare inter-contact timing, visible hits and the longest idle gap separately. If the model never uses the list, remove it.

## P-006 · Retain the initial feature while following local changes

Compare each candidate to the preceding match and the original. Align both images to the same pixel sampling grid. Keep a short velocity estimate for search and compensate bounded input latency. Reject competing matches and missing features. Log the motion sequence length and where a track breaks. A successful match counts only if the application visibly responds.

## P-013 · Use the compositor's window stream

Replace the unsupported Desktop Duplication path with Windows Graphics Capture. Start it alongside the socket and allow a separate initial device setup deadline. Normal desktop use can fall back to GDI. Trials must bind to the verified, fixed window before receiving pixels. They cannot open a monitor or fall back to desktop reads. Map that window to physical input coordinates and reject all foreign points. Capture first and final window pixels from the stream. Keep mouse samples outside the trial out of the log.

## P-009 · Drag timing

Interpret duration as time for the entire gripped path. Distribute it by physical path length, keep the real down and up edges, and check for cancellation at each segment. Physical input and scheduling overhead can lengthen the requested duration.

## P-012 · Preserve the user's pointer

The overlay used to copy GetPhysicalCursorPos on every paint. Give the SVG its own last commanded position and composite the same tip into the stream. Borrow Windows input for actual hover, movement and contact. After a completed discrete pointer group, return the unheld native pointer to its saved point only in the current control epoch and foreground. Leave the SVG at the contacted object. Never move the pointer back on takeover. Windows may still display its native cursor during motion. No system cursor settings are changed.

## P-006 · Capture once for both uses

Use a single continuous DXGI Desktop Duplication source while a request is active, with GDI fallback for inaccessible or spanning displays. Feed both the full resolution image encoder and the bounded local motion history. A new result waits for a sample after the action. Keep the camera running at the supported cadence between requests. Separate published samples from desktop updates, which exclude periods without a new desktop paint. Only the remote stream and attached tool results provide visual evidence to Gemini.

## P-006 · Keep motion between model decisions

Retain a short bounded history of downsized desktop pixels only while a request owns a view. Track a distinctive patch from the exact model-selected point through successive local frames. Require continuous evidence and a unique match through contact. The alternative of widening a single search after the model responds cannot distinguish crossing targets. No color, shape or application rule selects an object. Low contrast, long gaps and occlusion must fail closed. Check motion age, displacement, cursor endpoint and actual score independently.

## P-010 · Independent clocks

Schedule video from the last actual video write. A new revision wakes the same capture worker for a tool attachment without resetting that clock. The audio lane keeps priority. Repeated losses are logged and the operator sees one final explanation rather than the same per-step message.

## P-011 · Canonical action vocabulary

Normalize mouse down, up and already-held pathless movement before recording or validating effects. Keep the existing physical button bookkeeping and reject gestures with missing data.

## P-005 · Correct the failed midpoint test

Use the same foreground-root hit test for the visible image and the hand. Sample tiles of the real scoped desktop and withhold foreign tiles. A system window can have a large transparent region and a small interactive region. The first approach incorrectly assumed they had the same midpoint. The new method has finite tile resolution and may hide a narrow edge next to a notification.

## P-003 · Reduce redundant output

The model was rephrasing the goal and inventing correction strings on routine calls. Keep the input transcript and typed request in Rust and remove repeated summaries from the hand schema and wire response. The original user input remains in the conversation. Compare actual inter-call times. A smaller message cannot guarantee network or inference speed.

## P-009 · Treat contact duration as a motor parameter

Use a bounded local duration for an explicitly timed mouse hold or click. Own that down edge before releasing it. A release never waits on a duration. Cancellation and focus loss stop the interval. A hold without a duration still persists across instructions. Timing accuracy is limited by Windows scheduling.

## P-003 · Separate video cadence from a tool result

Background video is periodic. A requested image belongs in the tool response and can start capture when the hand finishes. Wake the existing capture worker on a changed revision and discard a superseded frame. Keep speech priority and the one-second floor for periodic video. Measure the interval from the last physical step to the response write, and the next decision separately. The risk is a capture immediately after a click seeing the old paint.

## P-005 · Respect foreground scope before encoding

The foreground-only recorder already rejects foreign window contact. In that same scope, blank only the areas physically covered by unrelated top-level windows before encoding an image. The original desktop remains intact. Windows belonging to dark do not hide the underlying image. This protects private notifications without revealing covered targets. Compare unmodified final captures against the transmitted pixels. A partially occluded task can still be impossible.

## P-002 · Follow-up

Use the drag origin as an edit anchor too. When the user has not changed windows, a different drag in a separate row must not inherit the previous unanchored typing patch. Do not automatically repeat text that might already have landed.

## P-001 · Verify the target window tree

A hit on an embedded renderer can have another PID. Compare the root of the actual hit window with the foreground window held at capture, and recheck immediately before contact. This removes the child PID assumption while rejecting a different top-level window even inside the same process. The risk is a real application whose popup uses a separate root. Record both comparisons. Retest against browser content and a covered point.

## P-002 · Bind a keyboard effect to its target

When a batch explicitly places the caret, anchor subsequent keyboard effects to that point. Use the same native pixel comparison as pointer effects there. Keyboard-only operations without an anchor stay conservative. A repeat on the same unchanged target must still be refused. Separate lines can be checked independently. A moved caret can still be ambiguous.

## P-004 · Use a single action-result path

The trial ends after one user instruction. A rejected motor command is feedback within that instruction. Send contact status and the next real image through the normal result path. A transport or physical takeover still ends a trial. The risk is repeated useless attempts, so retain the repeat guard and the overall deadline.
