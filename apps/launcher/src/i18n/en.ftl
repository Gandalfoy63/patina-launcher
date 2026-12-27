## Navigation and shell

nav-label = Main navigation
nav-home = Home
nav-library = Library
nav-downloads = Downloads
nav-settings = Settings
search-label = Search your library and the store
search-placeholder = Search your library and the store
search-short = Search
search-see-all = See all results for "{ $query }"
search-results = Search results
action-scan = Scan library
action-scanning = Scanning
scan-done = { $added ->
    [0] Library is up to date
    [one] 1 game added
   *[other] { $added } games added
}
scan-done-with-errors = { $added } added. { $failed ->
    [one] 1 source could not be read
   *[other] { $failed } sources could not be read
}

## Common actions

action-back = Back
action-back-to-library = Back to library
action-cancel = Cancel
action-continue = Continue
action-create = Create
action-delete = Delete
action-remove = Remove
action-retry = Try again
action-save = Save
action-see-all = See all
action-switch = Switch
saved = Saved

## Home

home-continue = Continue playing
home-recent = Recently added
home-installed = Installed
home-recently-played = Recently played
home-open-game = Game page
home-last-played = Last played
home-your-playtime = Your playtime
home-this-month = This month
home-recent-achievements = Latest achievements
home-achievements-empty = Achievements you unlock in Steam and RetroAchievements games show here.
home-community = New on the Depot
home-community-empty = No game has arrived yet.
home-community-unlinked = Link a Depot to see the games that arrive on it.
home-link-depot = Link a Depot
home-empty-title = Your library is empty
home-empty-description = Patina finds games from Steam and from your library folders. Scan to add them.
action-scan-now = Scan now

## Library

library-list-label = Game list
library-filter-label = Filter games by name
library-filter-placeholder = Filter by name
library-list-heading = { $count ->
    [one] All games (1)
   *[other] All games ({ $count })
}
library-list-empty = No game has that name
library-query = Results for "{ $query }"
library-title = Library
library-filters = Filters
library-filters-active = Filters ({ $count })
library-count = { $count ->
    [one] 1 game
   *[other] { $count } games
}
game-count = { $count ->
    [one] 1 game
   *[other] { $count } games
}
filter-installed-label = Installed state
filter-all-games = All games
filter-installed = Installed
filter-not-installed = Not installed
filter-store-label = Store
filter-all-stores = All stores
filter-platform-label = Platform
filter-all-platforms = All platforms
sort-label = Sort by
sort-title = Title
sort-recent = Recently played
sort-playtime = Playtime
sort-added = Recently added
view-label = View
view-grid = Grid view
view-list = List view
library-filtered-empty = No games match these filters
action-clear-filters = Clear filters
column-title = Title
column-platform = Platform
column-playtime = Playtime
column-last-played = Last played
column-size = Size

## Game page

action-play = Play
action-stop = Stop
action-show-folder = Show folder
action-create-shortcut = Create shortcut
shortcut-created = Shortcut created
game-opening = Opening
game-running = Playing now
game-installed = Installed
game-not-installed = Not installed
game-never-played = Never played
game-missing-title = This game is no longer in your library
game-no-description = No description yet.
game-tags = Genres and tags
game-developer = Developer
game-publisher = Publisher
game-released = Released
game-size = Size
game-added = Added
section-about = About
section-sources = Sources
section-launch-options = Launch options
stat-playtime = Playtime
stat-last-played = Last played
stat-sessions = Sessions
stat-average-session = Average session
stat-first-played = First played
source-version = Version { $version }
launch-arguments = Arguments
launch-arguments-help = Separated by spaces. Put values with spaces in quotes.
launch-environment = Environment variables
launch-environment-help = One NAME=value per line.
launch-runner = Runner
launch-runner-help = How this Windows game runs on Linux.
runner-default = Default (newest Proton)
runner-native = Native
runner-wine = Wine (system)
protondb-tier = ProtonDB: { $tier }
protondb-platinum = Platinum
protondb-gold = Gold
protondb-silver = Silver
protondb-bronze = Bronze
protondb-borked = Borked
protondb-pending = Pending

## Downloads

downloads-title = Downloads
downloads-empty-title = Nothing is downloading
downloads-empty-description = Games you download from a linked Depot appear here.

## Settings

settings-title = Settings
settings-general = General
settings-library = Library folders
settings-compatibility = Compatibility
settings-profiles = Profiles
settings-about = About
setting-language = Language
language-system = System default
library-no-art-folder = No artwork ({ $count })
setting-hide-games-without-art = Put games without artwork in a folder
setting-hide-games-without-art-help = They leave the library grid and wait in a No artwork folder at the end of the game list. A search still finds them.
setting-sharp-pictures = Sharper pictures
setting-sharp-pictures-help = Downloads larger covers, backgrounds, logos and icons in the background, a few games at a time. They take up to about 1 MB more per game. Turn it off to save disk space and memory.
setting-grid-density = Cover size
density-comfortable = Comfortable
density-compact = Compact
setting-start-with-os = Start with your computer
setting-start-with-os-help = Patina opens in the tray, ready to launch games.
setting-close-to-tray = Keep running in the tray when closed
setting-close-to-tray-help = Playtime is still tracked and the library stays up to date.
setting-auto-scan = Scan for new games automatically
setting-auto-scan-interval = Scan every
minutes = { $count } minutes
library-folders-description = Patina looks for games in these folders, sorted as platform, then format, then game.
library-folders-empty = No library folders yet
action-add-folder = Add folder
folder-free = { $free } free
folder-unavailable = Not connected
action-platform-folders = Create platform folders
platform-folders-title = Create platform folders
platform-folders-description = Adds a folder per console, then per file format, so each game has a place to go. Files dropped in a console's folder are recognised as that console's. Existing folders and files are left as they are.
platform-folders-preset-all = All consoles
platform-folders-preset-nintendo = Nintendo
platform-folders-preset-playstation = PlayStation
platform-folders-preset-xbox = Xbox
platform-folders-preset-sega = Sega
platform-folders-preset-none = Clear
platform-folders-formats = One folder per file format
platform-folders-formats-description = Matches the layout Patina uses when it sorts your games, such as ps2/iso.
action-create-folders = { $count ->
    [one] Create 1 folder
   *[other] Create { $count } folders
}
platform-folders-result = { $created ->
    [one] Created 1 folder.
   *[other] Created { $created } folders.
} { $existing ->
    [0] {""}
    [one] 1 was already there.
   *[other] { $existing } were already there.
}
platform-folders-blocked = A file is in the way, so these were skipped: { $paths }
runners-description = Proton and Wine run Windows games on Linux. Each game gets its own prefix.
runners-empty = No Proton or Wine found
action-install-proton = Install Proton-GE
proton-downloading = Downloading { $received } of { $total }
proton-installed = { $name } is installed
profile-active = Active
action-add-profile = Add profile
profile-name = Name
profile-delete-title = Delete this profile?
profile-delete-body = { $name } and its playtime and launch history are removed. Games stay installed.
about-version-number = Version { $version }
about-licence = Patina is free software under the GNU GPL 3.0 licence.
about-made-by = Made by
about-visit-studio = Visit the studio

## Onboarding

action-get-started = Get started
onboarding-depot-title = Link a Depot
onboarding-depot-body = A Depot is a game server run by you or a friend. Paste the link its owner sent you, or continue without one: you can link it later in Settings.
onboarding-depot-linked = Linked
onboarding-folder-title = Choose a library folder
onboarding-folder-body = Games you add or download go here, sorted by platform. Pick a drive with room to grow.
onboarding-folder-none = No folder chosen
onboarding-importing = Importing

# Onboarding scenes. onboarding-welcome-to is drawn in the logo's own lowercase letters.
onboarding-welcome-to = welcome to
onboarding-welcome-label = Welcome to Patina
onboarding-progress = Step { $current } of { $total }
onboarding-gather-scanning = Looking for your games
onboarding-gather-found = { $count ->
    [one] One game found
   *[other] { $count } games found
}
onboarding-gather-stores = { $count ->
    [one] From one store on this computer
   *[other] From { $count } stores on this computer
}
onboarding-gather-none = No games found yet. You can add a library folder in a moment, or later in Settings.
onboarding-gather-title = Your games
onboarding-gather-unread = Could not read { $stores }
onboarding-depot-features-left = Your games on a Depot
onboarding-depot-features-right = Play with friends
onboarding-depot-collection-title = Your game collection
onboarding-depot-collection-body = Install the games you host on every PC you link.
onboarding-depot-requests-title = Requests
onboarding-depot-requests-body = Ask for a game, and the Depot finds and downloads it.
onboarding-depot-saves-title = Saves that follow you
onboarding-depot-saves-body = PC saves go to the Depot after each session and come back on your other PCs.
onboarding-depot-friends-title = Friends and chat
onboarding-depot-friends-body = See what friends play, chat and send invites.
onboarding-depot-lan-title = LAN downloads
onboarding-depot-lan-body = Install from a PC on your network at full speed, checked by the Depot.
onboarding-drive-label = Drives on this computer
onboarding-drive-suggested = Suggested
onboarding-drive-removable = Removable
onboarding-drive-free = { $free } free
onboarding-drive-chosen = New games go to { $path }
onboarding-drive-none = No drives found. Choose a folder instead.
onboarding-taste-picked = { $count ->
    [0] None picked yet
    [one] One picked
   *[other] { $count } picked
}
onboarding-opening = Opening your library
launch-label = Patina is starting
settings-reduce-motion = Reduce motion
settings-reduce-motion-help = Turns off animations, including the launch scene and onboarding. Patina also follows your system's setting.
action-choose-folder = Choose another folder
action-skip-folder = Skip for now
action-finish-setup = Open my library

## Errors

error-screen = This screen could not be shown. Reload Patina to try again.
action-reload = Reload
error-title = Something went wrong
error-not_found = This item no longer exists.
error-invalid_input = Some values are not valid. Check them and try again.
error-already_running = This game is already running.
error-restarting = Patina is about to restart for an update. Try again when it is back.
error-not_installed = Install this game to play it.
error-launch_failed = The game could not start. Check its launch options.
error-runner_missing = Install Proton or Wine in Settings to run Windows games.
error-emulator_missing = Set up an emulator for this platform first.
error-network = Patina could not reach the network. Check your connection and try again.
error-not_linked = Link a Depot in Settings first.
error-depot_key_refused = The Depot refused this key. It may have been revoked: ask the Depot owner for a new link.
error-depot_refused = The Depot refused the request. Try again in a few minutes, or ask its owner to check the access mode.
error-disk_full = There is not enough free space in the library folder.
error-checksum_mismatch = The download is damaged. Try again.
error-storage = Patina could not read or write a file. Check the disk and its permissions.
error-internal = Patina hit an unexpected problem. Try again, and restart Patina if it continues.

## Stores

store-steam = Steam
store-gog = GOG
store-epic = Epic Games
store-itch = itch.io
store-ea = EA app
store-ubisoft = Ubisoft Connect
store-battlenet = Battle.net
store-xbox = Xbox
store-amazon = Amazon Games
store-manual = Library folder
store-depot = Depot

## Platforms

platform-pc = PC
platform-switch = Nintendo Switch
platform-n3ds = Nintendo 3DS
platform-wii_u = Wii U
platform-game_cube = GameCube
platform-wii = Wii
platform-nds = Nintendo DS
platform-n64 = Nintendo 64
platform-nes = NES
platform-snes = Super Nintendo
platform-gb = Game Boy
platform-gbc = Game Boy Color
platform-gba = Game Boy Advance
platform-ps1 = PlayStation
platform-ps2 = PlayStation 2
platform-ps3 = PlayStation 3
platform-ps4 = PlayStation 4
platform-psp = PSP
platform-xbox360 = Xbox 360
platform-genesis = Mega Drive
platform-saturn = Saturn
platform-dreamcast = Dreamcast
platform-ps5 = PlayStation 5
platform-xbox_series = Xbox Series

## Emulators

settings-emulators = Emulators
emulators-description = Patina downloads emulators from their official releases and keeps their settings and files apart from any copy you installed yourself.
emulators-empty = No emulators for these platforms yet
emulator-label = Emulator
emulator-name-unavailable = { $name } (no official download)
emulator-installed = Version { $version }
emulator-system-copy = Uses your installed copy
emulator-unavailable = No official download
emulator-not-installed = Not installed
emulator-downloading = Downloading { $received } of { $total }
action-install = Install
action-update = Update
action-uninstall = Uninstall
action-import = Import
action-replace = Replace
action-open-emulator-settings = Open emulator settings
system-files-title = System files
system-files-help = Dump these from your own console, or get them from your Depot. Patina never downloads them from anywhere else.
system-files-own-copy = Your installed copy keeps its own keys, firmware and BIOS.
system-file-switch_keys = Product keys
system-file-switch_firmware = Firmware
system-file-ps2_bios = BIOS
system-file-present = Imported
system-file-missing = Missing
action-get-from-depot = Get from Depot
emulator-recommended = Recommended
emulator-recommended-help = Your Depot has every system file this emulator needs.
emulator-name-recommended = { $name } (recommended)
system-files-depot-error = Could not reach your Depot to check its system files.

## Metadata

settings-metadata = Metadata
metadata-description = Patina fills in missing descriptions, genres and artwork. The Steam store and libretro need no account; the other services need a free key, from your linked Depot or your own, kept in your system keyring.
setting-fetch-metadata = Fetch details and artwork
setting-fetch-metadata-help = Each game is looked up at most once a month.
metadata-steamgriddb-help = Covers, heroes and logos made for launchers.
metadata-igdb-help = Descriptions, genres and release dates for console games. Uses a Twitch developer application.
metadata-api-key = API key
metadata-client-id = Client ID
metadata-client-secret = Client secret
metadata-key-saved = Key saved
metadata-key-none = No key
action-get-key = Get a key
action-refresh-metadata = Refresh all metadata
metadata-refreshing = Refreshing in the background.

## ROM verification

dat-files-title = ROM verification
dat-files-description = Import No-Intro or Redump DAT files. ROMs and discs whose hash matches get a Verified badge.
dat-files-empty = No DAT files imported
dat-files-filter = DAT files
dat-file-details = { $count ->
    [one] 1 entry
   *[other] { $count } entries
}, imported { $date }
action-import-dat = Import DAT file

## Game page, emulated games

section-dependencies = Requirements
dependencies-unsupported = Patina cannot start games for this platform yet.
game-verified = Verified
source-verified = Verified dump: { $name }
launch-emulator = Emulator
launch-emulator-help = Overrides the platform's emulator for this game.
launch-emulator-default = Platform default

error-system_files_missing = This emulator needs keys, firmware or a BIOS. Import them in Settings.
error-wrong_file = That file is not the one asked for. Check it and pick another.
error-unauthorized = The service refused the key. Check it and save it again.
error-keyring_unavailable = The system keyring is unavailable, so keys cannot be saved. Unlock or install a keyring service and try again.

## ROM reorganization

reorganize-title = Organize ROMs
reorganize-description = Move ROMs and disc images found in other folders into the library layout: platform, then format, then game. You see the plan first, and the last change can be undone.
action-organize-roms = Review the plan
action-undo-reorganize = { $count ->
    [one] Undo the last change (1 game, { $when })
   *[other] Undo the last change ({ $count } games, { $when })
}
reorganize-undone = { $count ->
    [one] 1 game put back.
   *[other] { $count } games put back.
}
reorganize-empty = Every ROM is already organized
reorganize-mode = What to do with the files
reorganize-mode-move = Move them
reorganize-mode-copy = Copy them and keep the originals
reorganize-summary = { $count ->
    [one] 1 game selected, { $size }
   *[other] { $count } games selected, { $size }
}
reorganize-item-size = { $count ->
    [one] 1 file, { $size }
   *[other] { $count } files, { $size }
}
reorganize-from = From
reorganize-to = To
reorganize-skipped = { $count ->
    [one] 1 game is left where it is
   *[other] { $count } games are left where they are
}
reorganize-skip-outside_references = its playlist lists files in other folders
reorganize-skip-target_exists = a file with the same name is already in the library
action-move-games = { $count ->
    [one] Move 1 game
   *[other] Move { $count } games
}
action-copy-games = { $count ->
    [one] Copy 1 game
   *[other] Copy { $count } games
}
reorganize-result = { $failed ->
    [0] { $done ->
        [one] 1 game organized.
       *[other] { $done } games organized.
    }
   *[other] { $done } organized, { $failed } could not be moved and were left in place.
}
action-done = Done

## Discover
nav-discover = Discover
nav-stats = Stats
nav-manage-profiles = Manage profiles
discover-tab-taste = Taste profile
discover-spotlight = Featured for you
discover-spotlight-picks = More picks
discover-view = View
discover-free-now = Free to keep now
discover-row-recommended = Recommended for you
discover-row-free_now = Free to keep now
discover-row-because_you_played = Because you played { $subject }
discover-row-new_releases = New releases
discover-row-top_sellers = Best sellers
discover-row-upcoming = Upcoming
discover-row-top_in_genre = Top in { $subject }
discover-row-on_sale = On sale
discover-row-something_different = Something different
discover-empty-title = Discover is getting ready
discover-empty-description = Patina reads the store front pages in the background. This needs an internet connection and takes a minute the first time.
discover-limited-title = No store games fit this profile
discover-limited-description = Store games show here once they have an age rating within this profile's limit.
discover-filtered-empty = No games match these filters
discover-taste-prompt-title = Get recommendations
discover-taste-prompt-body = Pick a few games you love, or play a little, and Patina will rank games for you.
discover-owned = In your library
discover-free = Free
discover-free-until = Free until { $date }
discover-coming-soon = Coming soon
discover-wishlisted = On your wishlist
points-percent = { $percent }%
points-summary = Score { $total } out of 100: { $parts }
points-reviews = reviews +{ $points }
points-fame = fame +{ $points }
points-players = players now +{ $points }
points-taste = your taste +{ $points }
points-wishlist = wishlisted +{ $points }
points-deal = on sale +{ $points }
points-ai = AI-generated content -{ $points }
points-ai-badge = AI content
reviews-none = No reviews yet
reviews-few = { $count ->
    [one] One review
   *[other] { $formatted } reviews
}
discover-show-more = More ({ $count })
discover-show-less = Show less
hover-released = Released { $date }
hover-coming = Coming { $date }
hover-reviews = All reviews
spotlight-screenshots = Screenshots
spotlight-screenshot = Screenshot { $number }
reviews-short = { $percent } ({ $count })
reviews-band = { $band } ({ $formatted })
reviews-overwhelmingly-positive = Overwhelmingly Positive
reviews-very-positive = Very Positive
reviews-positive-band = Positive
reviews-mostly-positive = Mostly Positive
reviews-mixed = Mixed
reviews-mostly-negative = Mostly Negative
reviews-negative = Negative
reviews-very-negative = Very Negative
reviews-overwhelmingly-negative = Overwhelmingly Negative
match-percent = { $percent }% match
match-played = You played { $title } { $hours } h
match-likes = likes { $reasons }
feedback-label = Rate this game
action-thumbs-up = More like this
action-thumbs-down = Less like this
action-not-interested = Not interested
action-pick-favourites = Pick favourites
action-refresh = Refresh
action-skip = Skip
action-close = Close
action-edit = Edit
action-like = Like
action-mute = Never show
action-reset = Reset

## Store game page
store-game-missing = This store game is no longer in Discover.
action-back-to-discover = Back to Discover
action-open-in-library = Open in library
action-view-on-store = View on store
action-add-to-wishlist = Add to wishlist
action-wishlisted = On wishlist
store-price = Price
store-releases = Releases
store-score = Metacritic score
store-reviews = Store reviews
store-age-rating = Age rating
store-age = { $age }+

## Wishlist and calendar
wishlist-empty-title = Your wishlist is empty
wishlist-empty-description = Add games from their page in Discover to follow their price and release date.
calendar-empty-title = Nothing on the calendar
calendar-empty-description = Release dates of upcoming and wishlisted games, and the end of free giveaways, show here.
calendar-release = Release
calendar-wishlisted-release = Wishlist release
calendar-free-until = Free giveaway ends

## Taste profile
taste-favourites = Favourites
taste-favourites-description = Games you love count strongly towards your recommendations.
taste-favourites-empty = No favourites yet
taste-learned = What Patina thinks you like
taste-learned-description = Learned from playtime, recent play, completion, thumbs and favourites. Like or never show anything to correct it.
taste-empty-title = Nothing learned yet
taste-empty-description = Play a few games or pick favourites, and your tastes appear here.
taste-kind-genre = Genres
taste-kind-tag = Tags
taste-kind-platform = Platforms
taste-kind-era = Decades
favourites-help = Select games you love. Each choice saves at once.
favourites-none-title = No games to pick from yet
favourites-none-description = Import your library or wait for Discover to read the store, then try again.
onboarding-taste-title = Pick a few games you love
onboarding-taste-body = They seed your recommendations in Discover. You can change them later in your taste profile.

## Completion and stats
completion-label = Completion
completion-none = No status
completion-backlog = Backlog
completion-playing = Playing
completion-beaten = Beaten
completion-abandoned = Abandoned
game-history = Playtime by month
game-history-empty = Sessions you play through Patina show here by month.
chart-show-table = Show table
chart-show-chart = Show chart
chart-month = Month
days = { $count ->
    [one] 1 day
   *[other] { $count } days
}
stats-title = Your stats
stats-total-playtime = Total playtime
stats-games-played = Games played
stats-of-total = { $count } of { $total }
stats-current-streak = Current streak
stats-longest-streak = Longest streak
stats-history = Played through Patina
stats-history-empty = Sessions you play through Patina show here by month.
stats-top-games = Most played
stats-platforms = Platforms
stats-genres = Genres
stats-none-played = Nothing played yet.
stats-no-genres = No genres known yet. They arrive with game metadata.
stats-completion = Completion
stats-completion-help = Set a status on any game page
stats-empty-title = No stats yet
stats-empty-description = Import your library, then play a game to see your stats here.

## Profiles with limits
setting-hide-adult = Hide adult games
setting-hide-adult-help = Hides adult and erotic games in the library, search and Discover. Child profiles always hide them.
profiles-locked = A child profile is active, so profiles and limits cannot change. Switch to another profile to manage them.
profile-child = Child profile
profile-child-help = A child profile cannot change profiles, limits or the content filter, and hides store games without an age rating.
profile-child-active-help = Switch to another profile before making this one a child profile.
profile-age-limit = Age limit
profile-age-limit-help = Hides games rated above this age (PEGI, USK or ESRB).
profile-no-age-limit = No limit
profile-age-limit-badge = PEGI { $age }
profile-has-pin = PIN
profile-edit-title = Edit { $name }
profile-set-pin = Set a PIN
profile-change-pin = Change the PIN
profile-pin-help = Asked when someone on a child profile switches to this profile. 4 to 8 digits.
profile-pin-length = A PIN has 4 to 8 digits.
profile-remove-pin = Remove the PIN
pin-title = Enter the PIN for { $name }
pin-label = PIN
error-profile_locked = A child profile cannot change profiles or limits.
error-wrong_pin = That PIN is not right. Try again.
error-too_many_attempts = Too many wrong PINs. Wait 30 seconds and try again.

## Depot and downloads
settings-depot = Depot
downloads-empty-linked = Install a game from { $depot } and it appears here.
downloads-schedule-link = Schedule and speed limit
downloads-bar-label = { $title }, open downloads
downloads-bar-queued = { $count ->
    [one] One download waiting
   *[other] { $count } downloads waiting
}
downloads-bar-percent = { $percent }%
downloads-bar-more = +{ $count } more
task-phase-downloading = Downloading
task-phase-installing = Installing
task-phase-completed = Installed
task-phase-failed = The install failed. Open Settings to try again.
downloads-current = Current download
downloads-queue = Up next ({ $count })
downloads-failed = Failed
downloads-completed = Completed
action-clear-finished = Clear completed
action-browse-depot = Browse Depot games
action-link-depot = Link Depot
action-unlink-depot = Unlink Depot
action-sync-depot = Sync now
action-pause = Pause
action-resume = Resume
action-move-up = Move up
action-move-down = Move down
action-cancel-download = Cancel download
action-remove-download = Remove from the list
download-downloading = Downloading
download-verifying = Checking files
download-installing = Installing
download-queued = Queued
download-paused = Paused
download-update-of = { $platform }, update
download-scheduled = Waiting for the download window
download-failed = The download failed.
download-installed = Installed
download-status = Status
download-speed-label = Speed
download-speed = { $speed }/s
download-time-left = Time left
download-under-a-minute = Under a minute
download-size = Downloaded
download-of = { $done } of { $total }
download-none = None
download-progress-label = { $title } download progress
download-graph-label = Download speed over the last minute, peak { $peak }
game-downloading = Downloading
game-updating = Updating
game-update-versions = Version { $from } to { $to }
game-update-new-build = New build
game-update-size = { $size } download
depot-link-heading = Linked Depot
depot-link-help = Paste the link the Depot owner sent you. It holds the Depot address and your key; the key is kept in the system keyring.
depot-link-label = Depot link
depot-child-not-allowed = A child profile cannot link a Depot. Ask a parent to link one from their profile.
depot-signed-in-as = Signed in as { $name }
depot-pinned = Certificate pinned
depot-never-synced = Not synced yet.
depot-synced = Synced { $when }.
depot-sync-done = { $count ->
    [one] 1 game on the Depot.
   *[other] { $count } games on the Depot.
}
depot-unlink-title = Unlink this Depot?
depot-unlink-description = Its games you have not installed leave the library, and the key is removed from this computer. Installed games stay and still play.
depot-confirm-title = Link this Depot?
depot-confirm-description = A link asks Patina to connect to this Depot. Link it only if you trust whoever sent it.
depot-confirm-replaces = This replaces your link to { $depot }.
depot-confirm-pinned = Patina will only accept this Depot's own certificate.
depot-confirm-public-certificate = This Depot uses a public certificate, checked like a website.
download-schedule-heading = Background downloads
download-schedule-help = Updates and scheduled downloads run only in this window. Downloads you start yourself begin at once.
download-window-start = From
download-window-end = Until
download-window-any-time = The same start and end time means any time of day.
setting-predownload-updates = Download updates in the background
setting-predownload-updates-help = New builds of games you installed from the Depot download in the window above and replace the old build. Your saves stay.
setting-pause-while-playing = Pause while a game runs
setting-pause-while-playing-help = Background downloads wait until you stop playing.
download-speed-limit = Speed limit
download-speed-limit-help = Applies to every download.
download-no-limit = No limit

## Game setup
setup-title = Set up before playing
setup-from-depot = The Depot owner listed what this game needs. Patina runs these steps once, before the first launch.
setup-detected = Patina found installers this game may need. Run the ones you want, then play.
setup-winetricks = Windows components
setup-manual-done = Done
setup-linux-only = Linux only
setup-step-done = Done
setup-report = Send these steps to the Depot owner
setup-report-help = The owner can make the steps you completed this game's setup for every player.
action-run-step = Run
action-setup-and-play = Set up and play
action-skip-setup = Skip setup
action-finish-and-play = Play

## Requests
nav-requests = Requests
requests-title = Requests
requests-help = Games and system files you asked the Depot owner for. You get them here once they are ready.
requests-no-depot = Link a Depot to request games
requests-no-depot-help = Requests go to the owner of the Depot your launcher is linked to.
action-open-depot-settings = Open Depot settings
requests-empty = No requests yet
requests-empty-help = When the Depot does not have a game, ask its owner from the game's page in Discover.
action-browse-discover = Browse Discover
requests-open = { $count ->
    [one] Open, 1 request
   *[other] Open, { $count } requests
}
requests-closed = Closed
request-system-file-title = { $file } for { $platform }
request-asked-on = Asked on { $date }
request-following = Following
request-others = { $count ->
    [one] 1 other person asked
   *[other] { $count } other people asked
}
action-withdraw = Withdraw
request-declined = The owner declined this request.
request-declined-because = The owner declined this request: { $reason }
request-timeline = Request progress
request-status-requested = Requested
request-status-approved = Approved
request-status-searching = Searching
request-status-found = Found
request-status-downloading = Downloading
request-status-importing = Importing
request-status-ready = Ready
request-status-declined = Declined
request-status-cancelled = Withdrawn
action-request-game = Request game
action-notify-me = Notify me
action-request-from-depot = Request from Depot
system-file-requested = Requested
action-open-game = Open game

notifications-title = Notifications
notifications-button = Notifications
notifications-button-unread = Notifications, { $count } unread
notifications-unread = Unread
notifications-empty = Nothing new. Request updates, new builds and Depot alerts show here.
action-clear-notifications = Clear all
notification-request-requested = You asked for { $title }.
notification-request-approved = The Depot owner approved your request for { $title }.
notification-request-searching = The Depot is looking for { $title }.
notification-request-found = The Depot found { $title }.
notification-request-downloading = The Depot is downloading { $title }.
notification-request-importing = The Depot is adding { $title } to its library.
notification-request-ready = { $title } is ready to install.
notification-request-declined = The Depot owner declined your request for { $title }.
notification-request-cancelled = Your request for { $title } was withdrawn.
notification-update = A new version of { $title } is ready to download.
notification-update-version = { $title } { $version } is ready to download.
notification-alert-disk_low = The Depot is almost out of disk space.
notification-alert-storage_unavailable = A Depot storage folder cannot be reached.
notification-alert-scan_failed = The Depot could not scan its library.
notification-alert-backup_failed = The Depot backup failed.
notification-alert-import_failed = A Depot import failed.
settings-notifications = Notifications
settings-notifications-hint = The bell keeps every notification. These choose which ones also appear on the desktop while Patina is in the background.
settings-notify-requests = Request updates
settings-notify-requests-hint = When the Depot owner approves, declines or delivers something you asked for.
settings-notify-updates = Game updates
settings-notify-updates-hint = When the Depot has a new version of an installed game.
settings-notify-alerts = Depot alerts
settings-notify-alerts-hint = When the Depot owner chose you to hear about disk space, storage, scans and backups.
notification-alert-search_unavailable = A Depot search source is not answering.
notification-alert-downloader_unavailable = The Depot cannot reach its download client.

action-install-with-steam = Install with Steam
action-install-with-gog = Install with Heroic
action-install-with-epic = Install with Heroic
action-install-with-itch = Install with itch
action-install-with-amazon = Install with Heroic
game-owned-not-installed = Owned, not installed
game-install-opened = Finish the install there; the game shows up at the next scan.

# Saves
section-saves = Saves
action-back-up-saves = Back up now
action-restore = Restore
saves-unsupported = Save location unknown
saves-unsupported-hint = Patina finds saves through the Ludusavi manifest, which does not list this game yet.
saves-files-here = { $count ->
    [one] One save file on this computer.
   *[other] { $count } save files on this computer.
}
saves-backed-up = Saves backed up.
saves-nothing-to-back-up = No save files found yet. Play the game first.
saves-depot-unreachable = The Depot did not answer, so only backups on this computer are listed.
saves-empty = No backups yet. Patina backs up saves after each session.
saves-entry-detail = { $count ->
    [one] One file
   *[other] { $count } files
}, { $size }, { $playtime } played
saves-on-this-computer = On this computer
saves-on-depot = On the Depot
saves-reason-session = After playing
saves-reason-manual = Backed up by hand
saves-reason-before_restore = Before a restore
saves-reason-from_depot = From the Depot
saves-restore-title = Restore saves
saves-restore-body = Replace this game's saves with the backup from { $date } on { $device }? The current saves are backed up first, so you can go back.
saves-restored = { $count ->
    [one] Restored one file.
   *[other] Restored { $count } files.
}
setting-back-up-saves = Back up PC saves
setting-back-up-saves-help = After each session, keep a copy of the game's saves. The 10 newest stay on this computer.
settings-sync-saves = Sync saves through the Depot
settings-sync-saves-hint = Send save backups to the Depot, and before you play, restore newer saves made on another computer.
saves-unsupported-emulator-hint = Patina backs up console saves for games run in the Eden, Citron or PCSX2 that Patina installed, once the game's title id or serial is known.

# Achievements
section-achievements = Achievements
achievements-milestones = Patina milestones
milestone-first_launch = First launch
milestone-one_hour = One hour played
milestone-ten_hours = Ten hours played
milestone-beaten = Beaten
milestone-reached = Reached
milestone-not-yet = Not yet
achievements-need-steam-key = Steam achievements need a Steam key, on your Depot or your own.
action-open-metadata-settings = Open metadata settings
achievements-stale = Steam did not answer, so this list may be out of date.
achievements-steam-count = Steam achievements: { $unlocked } of { $total }
achievements-progress = Achievements unlocked
achievements-self-reported-hint = This copy is not from Steam, so tick the achievements you earned. They are marked self-reported and do not count for leaderboards.
achievements-hidden = Hidden achievement
achievements-unlocked-on = Unlocked { $date }
achievements-percent = { $percent } % of players
achievements-self-reported = Self-reported
achievements-earned = Earned
metadata-steam-help = Your own Steam Web API key, for achievement lists and the Steam games you own but have not installed. Your Steam profile's game details must be public for Steam to share them.
achievements-need-retro-key = RetroAchievements needs your username, and a key on your Depot or your own.
achievements-retro-count = RetroAchievements: { $unlocked } of { $total }, { $points } points
achievements-points = { $points } points
achievements-hardcore = Hardcore
metadata-retroachievements-help = Your Web API key, for achievement progress on NES, SNES, Game Boy, Game Boy Color, Game Boy Advance and Nintendo 64 games.
metadata-username = Username

# LAN downloads
settings-lan = Local network
settings-lan-hint = Depot downloads come from launchers on your network that already have the game, when there are any. Every file is checked against the Depot.
settings-lan-sharing = Share my Depot games on the local network
settings-lan-sharing-hint = Other launchers can download the Depot games installed here. Sharing pauses while you play.
settings-lan-scope = Who can download from this computer
settings-lan-scope-own_devices = Only my own devices
settings-lan-scope-depot_people = Anyone the Depot allows

# Big Picture
big-picture-open = Open Big Picture
big-picture-leave = Leave Big Picture
big-picture-leave-hint = Leave Big Picture (F11)
big-picture-card-pill = On a selected card, show
big-picture-card-playtime = Playtime
big-picture-card-age = Age rating
big-picture-card-players = Co-op or solo
card-age = { $age }+
card-coop = Co-op
card-solo = Solo
big-picture-hint-select = Select
big-picture-hint-back = Back
big-picture-hint-search = Search
big-picture-hint-power = Power
big-picture-hint-play = Play
big-picture-details = Details
big-picture-row-depot = New on your Depot
glyph-cross = Cross
glyph-circle = Circle
glyph-square = Square
glyph-triangle = Triangle
glyph-menu = Menu
glyph-view = View
osk-label = On-screen keyboard
osk-backspace = Delete
osk-space = Space
osk-done = Done
osk-enter = Go
osk-shift = Shift
osk-symbols = Symbols
osk-letters = Letters
osk-accents = Accents
osk-suggestions = Suggestions
power-title = Power
power-exit = Leave Big Picture
power-switch_to_desktop = Switch to desktop
power-sleep = Sleep
power-restart = Restart
power-shut_down = Shut down
power-confirm-restart = Restart the computer now? Unsaved work in other apps is lost.
power-confirm-shut_down = Shut down the computer now? Unsaved work in other apps is lost.
settings-big-picture = Big Picture
big-picture-start = Opening Big Picture
big-picture-home-button = Open with the controller's Home button
big-picture-home-button-hint = Works from anywhere while no game is running. Windows keeps this button for Xbox Game Bar, so use the combo below there.
big-picture-combo = Open by holding the quit combo
big-picture-combo-hint = For when the Home button is taken. The quit combo is Select and Start unless changed in Emulators. While an emulated game runs, it quits the game instead.
big-picture-at-login = Start in Big Picture with the computer
big-picture-at-login-hint = For a couch PC or a handheld. Needs Start with your computer in General.
big-picture-new-display = Switch when a TV becomes the main display
big-picture-new-display-hint = And back to the desktop when it is disconnected.
big-picture-after-sleep = Come back in Big Picture after sleep
big-picture-look = Look and sound
big-picture-distance = Screen distance
big-picture-distance-hint = Farther makes text and covers larger.
big-picture-distance-near = Near, like a handheld
big-picture-distance-normal = Normal
big-picture-distance-far = Far, like a TV across the room
big-picture-motion = Animated backgrounds
big-picture-motion-hint = A slow movement of the focused game's art, or of its light on Linux, paused after a minute without input. Off when the system asks for reduced motion.
big-picture-sounds = Menu sounds
big-picture-rumble = Rumble
big-picture-rumble-hint = A light rumble on moves and selections, where the controller and system support it.
big-picture-level-0 = Off
big-picture-level-20 = Low
big-picture-level-40 = Medium
big-picture-level-70 = High
big-picture-level-100 = Full
big-picture-session = Patina session
big-picture-session-hint = Adds Patina to the login screen as a session of its own: Patina full screen in gamescope, like a console. Switch to desktop in the power menu goes back to the desktop you install it from.
big-picture-session-no-gamescope = Install gamescope first, for example with pacman -S gamescope.
big-picture-session-installed = Installed
big-picture-session-other = Installed for another copy of Patina
big-picture-session-install = Install session
big-picture-session-remove = Remove session
big-picture-menu = App menu
big-picture-menu-hint = An AppImage adds nothing to the app menu by itself. Add Patina and Patina Big Picture to it.
big-picture-menu-hint-deck = Add Patina and Patina Big Picture to the app menu, then in Steam choose Add a non-Steam game and pick Patina Big Picture to play from Game Mode.
big-picture-menu-add = Add to the app menu
big-picture-menu-update = Update the app menu

# Friends and privacy
nav-friends = Friends
friends-title = Friends
friends-empty-title = No friends yet
friends-empty-description = Add people from the Feed page, where everyone on the Depot is listed.
friends-incoming = Asked you
friends-you = Your status
friends-status = Status message
friends-status-placeholder = What are you up to?
friends-add = Add friend
friends-cancel = Cancel request
friends-accept = Accept
friends-decline = Decline
friends-remove = Remove friend
presence-offline = Offline
presence-online = Online
presence-away = Away
presence-playing = Playing { $title }
person-missing = This person is not on the Depot
person-member-since = On the Depot since { $date }
person-stats = Stats
person-total-playtime = Playtime
person-games-played = Games played
person-no-recent = No games played yet.
person-stats-hidden = Not shared with you.
notification-friend-request = { $name } sent you a friend request.
settings-notify-friends = Friend requests
settings-notify-friends-hint = When someone on the Depot asks to be your friend.
settings-privacy = Privacy
privacy-pause-tracking = Pause tracking
privacy-pause-tracking-hint = Play without recording playtime or telling the Depot what you play. A badge in the top bar shows while it is on.
privacy-tracking-paused = Tracking paused
privacy-needs-depot = Link a Depot to choose who sees your profile, stats and activity.
privacy-depot = On the Depot
privacy-depot-hint = The Depot applies these to everything it sends, so hidden sections never reach other launchers.
privacy-visibility-community = Everyone on the Depot
privacy-visibility-friends = Friends
privacy-visibility-me = Only me
privacy-section-profile = Profile
privacy-section-profile-hint = Your status message and bio.
privacy-section-stats = Stats
privacy-section-stats-hint = Playtime and recent games.
privacy-section-activity = Activity
privacy-section-activity-hint = Whether you are online and what you are playing.
privacy-section-played_together = Played together
privacy-section-played_together-hint = The friends you play with and your shared games.
privacy-invisible = Appear offline
privacy-invisible-hint = Nobody sees you online or in game.
privacy-hidden-games = { $count ->
    [0] No hidden games. Hide a game from its page.
    [one] 1 hidden game. Hidden games never show in your presence, activity or stats.
   *[other] { $count } hidden games. Hidden games never show in your presence, activity or stats.
}
section-privacy = Privacy
game-hide-from-friends = Hide from friends
game-hide-from-friends-hint = Never show this game in your presence, activity or stats on the Depot.

# Activity feed and reviews
feed-new-game = { $title } arrived on the Depot
feed-no-comments = No comments yet.
feed-comment = Comment
feed-comment-placeholder = Write a comment
feed-send = Send
feed-delete-comment = Delete comment
feed-empty-title = No games yet
feed-empty-description = Games show here when they arrive on the Depot.
feed-load-more = Load more
section-reviews = Reviews
review-positive = Recommended
review-negative = Not recommended
review-ask = Would you recommend it?
review-yours = Your review
review-recommend = Recommend
review-not-recommend = Not for me
review-text = Review
review-placeholder = Say why, if you like
review-save = Save review
review-delete = Delete review
review-none = No reviews on this Depot yet.
review-summary = { $positive } recommend it, { $negative } do not

# Chat
nav-chat = Chat
nav-unread = { $count ->
    [one] 1 unread
   *[other] { $count } unread
}
friends-message = Message
chat-title = Chat
chat-conversations = Conversations
chat-no-friends = Add friends to message them.
chat-pick = Choose a conversation
chat-pick-description = Friends on the Depot are on the left. Messages stay on the Depot; its owner reads only messages someone reports.
chat-missing = This person is not on the Depot
chat-say-hello = No messages yet
chat-deleted = Message deleted
chat-delete = Delete message
chat-report = Report to the Depot owner
chat-reported = Reported
chat-block = Block
chat-unblock = Unblock
chat-older = Show older messages
chat-empty = Say hello to { $name }.
chat-messages = Messages
chat-you-blocked = You blocked this person. Unblock them to send messages.
chat-cannot-send = You can message friends only, and not someone who blocked you.
chat-message = Message
chat-placeholder = Write a message
chat-link-game = Game
chat-enter-hint = Enter sends, Shift+Enter adds a line
chat-key-disabled = The Depot owner turned chat off for this device.
chat-muted = The Depot owner muted your chat until { $date }.
notification-chat-message = { $name } sent you a message.
settings-notify-chat = Chat messages
settings-notify-chat-hint = When a friend sends you a message, once until you read it.

# Play together
section-play-together = Play with friends
together-netplay-hint = Host a netplay game in RetroArch and invite friends. They connect to this computer on your network or over a VPN such as Tailscale; Patina does not relay the game.
together-invite-hint = Invite friends to play. They start the game on their side and meet you in its own multiplayer.
together-host = Host netplay
together-invite = Invite friends
together-host-title = Host { $title }
together-invite-title = Invite friends to { $title }
together-host-start = Host and invite
together-invite-send = Send invites
together-address = Address friends connect to
together-address-hint = This computer's address on the way to the Depot. Change it if friends reach you another way.
together-port = Port
together-friends = Friends to invite
together-no-friends = Add friends on the Friends page to invite them.
invite-netplay = { $name } invites you to netplay { $title }
invite-plain = { $name } invites you to play { $title }
invite-not-in-library = The game is not in your library.
invite-join = Join
invite-play = Play
invite-decline = Decline
notification-invite = { $name } invites you to play { $title }.
privacy-discord = Show what I play on Discord
privacy-discord-hint = Discord shows the game and how long you have played, while the Discord app is open. Invisible mode, Pause tracking and games hidden on the Depot stay off Discord.

# Discord sign-in
discord-sign-in-heading = Sign in with Discord
discord-sign-in-help = When the Depot's owner set up Discord, sign in with your Discord account instead of a link. Patina opens the sign-in in your browser and comes back here.
discord-sign-in-address = Depot address
discord-sign-in-waiting = Finish signing in in your browser.
action-sign-in-discord = Sign in with Discord
discord-login-signed_in-title = Depot linked
discord-login-signed_in = Discord signed you in, and this device has its own key now.
discord-login-pending-title = Waiting for the owner
discord-login-pending = The Depot's owner has not let your Discord account in yet. They have been asked; sign in again once they have.
discord-login-refused-title = Sign-in refused
discord-login-refused = Your account is turned off on this Depot. Ask its owner.
discord-login-cancelled-title = Sign-in cancelled
discord-login-cancelled = Discord did not sign you in. Try again when you are ready.
discord-login-expired-title = Sign-in expired
discord-login-expired = The sign-in took too long or was already used. Start it again from Patina.
discord-login-failed-title = Sign-in failed
discord-login-failed = Discord or the Depot did not answer as expected. Try again in a moment.
downloads-quota-day = { $used } of { $total } downloaded from the Depot in the last 24 hours.
downloads-quota-month = { $used } of { $total } downloaded from the Depot in the last 30 days.
downloads-quota-used-up = New downloads wait until older ones leave that window.
error-quota_reached = This device used its Depot download allowance. Downloads go on once older ones leave the window, or ask the Depot's owner.
error-sharing_allowance_reached = You used your space for shared emulator data on the Depot. Remove one of your shared caches, or ask the Depot's owner.
error-depot_storage_full = The Depot's disk is almost full. Ask the Depot's owner to free some space.

# Patina updates
app-updates-heading = Patina updates
app-updates-channel = Channel
app-updates-channel-hint = Beta gets new features earlier, with more bugs. Every update is checked against Patina's signature before it installs.
app-updates-channel-stable = Stable
app-updates-channel-beta = Beta
app-updates-automatic = Look for updates at start and once a day
app-updates-current = Patina is up to date.
app-updates-available = Patina { $version } is available. You have { $current }.
app-updates-failed-before = This version did not start properly on this PC before. You can try it again.
app-updates-packaged = A package manager installed Patina on this PC. It also updates it.
action-check-updates = Check again
notification-app-update = Patina { $version } is ready to install.
action-update-now = Update now
action-update-later = Later
action-whats-new = What's new
action-cancel-update = Cancel update
action-update-after-game = Update when the game closes
action-repair-patina = Repair Patina
action-open-download-page = Open the download page
action-open-update-log = Open the update log
action-show-progress = Show progress
app-update-ready-title = Patina { $version } is ready
app-update-ready-text = You have Patina { $current }. Patina downloads the update, closes and opens again by itself. Your library and settings stay as they are.
app-update-busy-title = Updating Patina
app-update-progress = Progress of the update
app-update-steps = Steps of the update
app-update-step-downloading = Download
app-update-step-checking = Check the new version
app-update-step-installing = Install
app-update-step-restarting = Restart Patina
app-update-step-done = Done
app-update-amount = { $received } of { $total }
app-update-percent = { $percent }%
app-update-by-itself = Patina closes and opens again by itself. There is nothing you need to do.
app-update-restarting-now = Patina closes now and opens again by itself in a few seconds.
app-update-waiting-title = Patina updates after your game
app-update-waiting-text = The update starts by itself when the game closes. You can close this message.
app-update-failed-title = Patina was not updated
app-update-unchanged = The Patina you have still works. Nothing in it was changed.
app-update-not-undone-title = Patina could not go back
app-update-repair-failed-title = Patina was not repaired
app-update-still-missing = Patina works until you close it. Repair it before that, or download it again.
app-update-failure-offline = Patina could not reach the update server. Check your connection and try again.
app-update-failure-damaged = The download does not match Patina's signature, so Patina threw it away. Try again.
app-update-failure-disk_full = There is not enough free space. Make sure { $needed } is free on the disk that holds Patina and its library, then try again.
app-update-failure-disk_full-unknown = There is not enough free space. Free some on the disk that holds Patina and its library, then try again.
app-update-failure-read_only = Patina cannot change the folder it is in. Move it to a folder of your own, or download the new version yourself.
app-update-failure-game_running = A game is running, so Patina did not start the update. It can update when the game closes.
app-update-failure-cannot_start = The new version does not run on this PC, so Patina did not install it. A later version may work.
app-update-failure-another_patina = Another Patina is open. Close it and try again.
app-update-failure-busy = Patina is still installing a game or backing up saves. Try again when that is done.
app-update-failure-cannot_go_back = This version did not start properly before, and Patina could not put the version before it back. You can go on with this one. If it gives you trouble, download Patina and install it again.
app-update-failure-unexpected = Something unexpected stopped the update. Try again, and open the update log if it continues.
app-update-rolled-back-title = Patina went back to { $version }
app-update-rolled-back-text = Patina { $failed } did not start properly on this PC, so the version that worked is back. Your library is still here.
app-update-rolled-back-next = Patina will not offer { $failed } again by itself. A later version may fix the problem.
app-update-missing-title = Patina's file is gone
app-update-missing-text = Patina works until you close it, but it cannot start again: its file was moved or deleted. If you moved it, close Patina and start it from its new place. If not, repair it now.
app-update-broken-title = Patina's file is damaged
app-update-broken-text = Patina works until you close it, but it cannot start again: its file is damaged. Repair it now to download it again.
app-update-repaired-title = Patina is repaired
app-update-repaired-text = Patina's file is back in its place.

# Customization
action-collections = Collections
action-choose-image = Choose image
action-rename = Rename
action-save-filters = Save as collection
action-rename-collection = Rename collection
action-delete-collection = Delete collection
edit-game-title = Edit game
edit-game-help = Your changes stay when metadata is refreshed. Reset puts back what metadata gave.
edit-game-name = Name
edit-game-tags = Tags
edit-game-tags-hint = Separate tags with commas.
edit-art-heading = Art
edit-art-cover = Cover
edit-art-hero = Hero
edit-art-logo = Logo
edit-art-images = Images
collections-for-game = Collections
collections-empty = No collections yet. Create one below.
collections-new = New collection
collection-name = Name
collection-save-title = Save as collection
collection-save-help = A smart collection keeps these filters, so games join it on their own.
collection-delete-title = Delete { $name }?
collection-delete-help = The games stay in your library.
collection-empty-title = This collection is empty
collection-empty-description = Add games from their page with Collections.
filter-collection-label = Collection
filter-all-collections = All collections
settings-appearance = Appearance
appearance-theme = Theme
appearance-theme-dark = Dark
appearance-theme-light = Light
appearance-theme-high_contrast = High contrast
appearance-accent = Accent colour
appearance-accent-help = Used for focus, the selected item and links. Play, Install and Download stay green.
appearance-accent-sky = Sky
appearance-accent-violet = Violet
appearance-accent-rose = Rose
appearance-accent-teal = Teal
appearance-imported-themes = Imported themes
appearance-imported-help = A theme is a CSS file of Patina colour tokens, such as --color-canvas: oklch(0.2 0.03 260); It applies over the theme above.
appearance-no-themes = No themes imported.
appearance-active-theme = Imported theme in use
appearance-no-custom-theme = None
appearance-theme-colours = { $count ->
    [one] { $count } colour
   *[other] { $count } colours
}
appearance-delete-theme = Delete { $name }
appearance-import-theme = Import theme
appearance-theme-files = Theme files
section-community = Community
section-compatibility = Compatibility
community-links = Links
community-link-website = Official site
community-link-pc_gaming_wiki = PCGamingWiki
community-link-steam_community = Steam community
community-link-reddit = Find on Reddit
community-link-mod_io = Find mods on mod.io
community-news = News and patch notes
community-patch-notes = Patch notes
community-news-unavailable = Steam news could not be loaded. Try again later.
compat-perfect = Perfect
compat-playable = Playable
compat-in_game = In game, with problems
compat-menus = Menus only
compat-broken = Does not start
compat-none = No compatibility data for this game yet.
compat-pcsx2-list = PCSX2 compatibility list:
compat-depot-unavailable = Reports from your Depot could not be loaded.
compat-no-reports = Nobody on your Depot has reported on this game yet.
compat-my-report = Your report for { $emulator }
compat-rating = How it runs
compat-note = Note
compat-note-hint = Settings that helped, problems you saw
action-share-report = Share report
action-update-report = Update report
section-screenshots = Screenshots
screenshots-add = Add screenshots
screenshots-empty = No screenshots yet
screenshots-empty-help = Steam screenshots of this game show here on their own. Add others from a folder.
screenshots-open = Screenshot from { $date }
screenshots-on-depot = On Depot
screenshots-depot-only = { $count ->
    [one] { $count } screenshot on your Depot only
   *[other] { $count } screenshots on your Depot only
}
screenshots-depot-unavailable = Screenshots on your Depot could not be listed.
screenshots-from-steam = Steam keeps this picture: delete it in Steam.
action-get-screenshot = Get it
action-delete-from-depot = Delete from Depot
action-keep-on-depot = Keep on Depot
action-show-in-folder = Show in folder
action-previous = Previous
action-next = Next
settings-sync-screenshots = Keep screenshots on the Depot
settings-sync-screenshots-hint = Uploads each game's screenshots every 30 minutes, so your other devices can get them.
settings-backup = Backup
backup-export = Export a backup
backup-export-help = One file with your library, profiles, play history, collections, metadata edits, themes and settings. It holds no keys, passwords, PINs or Depot links, and no install folders.
backup-import = Import a backup
backup-import-help = Adds what the file has and this computer lacks. Nothing here is deleted. Games without a store or ROM folder on this computer show as not installed until a scan finds them. Set profile PINs again after importing.
backup-files = Patina backups
backup-exported = Backup saved.
backup-imported = Imported { $games } games, { $profiles } profiles, { $sessions } play sessions, { $collections } collections and { $edits } edits.
action-export-backup = Export
action-import-backup = Import
action-decline = Decline
action-invite = Invite
action-cancel-invite = Cancel invite
action-add-game = Add game
action-plan-event = Plan event
action-cancel-event = Cancel event
section-leaderboard = Leaderboard
leaderboard-title = Leaderboard
leaderboard-metric = Ranked by
leaderboard-period = Period
leaderboard-metric-playtime = Playtime
leaderboard-metric-achievements = Achievements
leaderboard-metric-retro_points = RetroAchievements points
leaderboard-period-week = Last 7 days
leaderboard-period-month = Last 30 days
leaderboard-period-all = All time
leaderboard-empty = Nobody to rank yet for this period.
leaderboard-help = Playtime counts what the Depot saw while Patina ran. Achievements count store-tracked unlocks, never ticked ones. People whose stats are hidden from you, and hidden games, are left out.
challenges-title = Challenges
challenge-goal-beat = Beat { $title }
challenge-goal-playtime = Play the most, any game
challenge-goal-playtime-game = Play { $title } the most
challenge-goal-unlock = Unlock { $achievement } in { $title }
challenge-ended = Ended { $date }
challenge-ends = Ends { $date }
challenge-starts = Starts { $date }
challenge-no-results = Nobody has made it yet.
challenge-not-started = Results show once it starts.
challenge-results = Results
challenge-more = { $count ->
    [one] and { $count } more
   *[other] and { $count } more
}
privacy-public-page = Public page
privacy-public-page-hint = A read-only web page of your profile on the Depot, for people without Patina. It shows only sections set to everyone on the Depot, never your presence, chat or hidden games. Anyone with the link can open it; outside your home network only when the Depot is public.
privacy-public-page-on = Share a public page
privacy-public-link = Your link
privacy-public-link-once = Copy it now: the Depot keeps only a fingerprint of it, so Patina cannot show it again.
privacy-public-link-hidden = Your page has been on since { $date }. Make a new link to share it again; the old link stops working.
action-copy-link = Copy link
action-copied = Copied
action-new-link = Make a new link
action-open-recap = See your year
notification-year-in-review = Your { $year } in games is ready to look back on
recap-label = Year in review
recap-title = Your { $year } in games
recap-year = Year
recap-empty-title = No year to look back on yet
recap-empty-description = A year in review opens on 1 December for the year's games launched through Patina.
recap-progress = Part { $current } of { $total }
recap-step = { $current } / { $total }
recap-playtime = Played
recap-games-played = { $count ->
    [one] game played
   *[other] games played
}
recap-days-played = { $count ->
    [one] day with a session
   *[other] days with a session
}
recap-top-games = Most played
recap-highlights = Highlights
recap-top-platform = Top platform, { $playtime }
recap-busiest-month = Busiest month, { $playtime }
recap-sessions = { $count ->
    [one] session
   *[other] sessions
}
recap-beaten = { $count ->
    [one] { $count } game beaten
   *[other] { $count } games beaten
}
recap-taste = Your taste this year
recap-genre-new = New this year
recap-genre-before = { $playtime } the year before
recap-together = With your Depot
recap-together-empty = No sessions with friends or rare achievements on the Depot this year.
recap-played-with = Played with you most, { $playtime } together
recap-rarest = Rarest achievement, in { $game }: { $count } of { $players } players on the Depot have it
recap-depot = The Depot's year
recap-players = { $count ->
    [one] player
   *[other] players
}
recap-new-games = { $count ->
    [one] new game
   *[other] new games
}
recap-requests = { $count ->
    [one] request fulfilled
   *[other] requests fulfilled
}
recap-depot-most-played = Most played
recap-depot-most-active = Most active
recap-depot-together = Played together
recap-depot-game = { $playtime }, { $count ->
    [one] { $count } player
   *[other] { $count } players
}
recap-depot-privacy = Only people who share their stats with the whole Depot count here.
recap-share = Share your year
recap-share-hint = Copy it and send it to whoever you like.
recap-post-top = My { $year } in games: { $playtime } played, most of it in { $title }.
recap-post = My { $year } in games: { $playtime } played.
recap-shared = Copied
settings-clips = Clips
section-clips = Clips
clips-hint = Patina keeps the last moments of play in a replay buffer while a game runs, and saves them as a clip when you ask or when you unlock an achievement. Clips stay on this computer.
clips-recorder = Recorder
clips-gsr-system = gpu-screen-recorder is installed. It encodes on your graphics card.
clips-gsr-flatpak = gpu-screen-recorder from Flatpak is installed. It encodes on your graphics card.
clips-ffmpeg-patina = FFmpeg is installed for Patina. It encodes on NVIDIA or AMD graphics cards.
clips-ffmpeg-system = FFmpeg from this computer is used. It encodes on NVIDIA or AMD graphics cards.
clips-missing-linux = Install gpu-screen-recorder (pacman -S gpu-screen-recorder, or com.dec05eba.gpu_screen_recorder from Flathub), then come back.
clips-missing-windows = Clips need FFmpeg. Patina can download it and check it before use.
clips-install-ffmpeg = Download FFmpeg
clips-enabled = Keep a replay buffer while playing
clips-enabled-hint = Records the screen while a game runs, and keeps only the last seconds until you save them.
clips-length = Clip length
clips-seconds = { $count ->
    [one] { $count } second
   *[other] { $count } seconds
}
clips-on-achievement = Save a clip on achievement unlocks
clips-on-achievement-hint = For Steam games, with your Steam Web API key set in Metadata.
clips-audio = Record game sound
clips-audio-hint = On Linux. Clips on Windows have no sound yet.
clips-hotkey = Save clip shortcut
clips-hotkey-hint = Such as Alt+F10. On Wayland, add a shortcut in your desktop settings that starts Patina (its program or AppImage) with --save-clip.
clips-empty-title = No clips yet
clips-empty-description = Turn on the replay buffer in Settings, Clips, then save a clip while you play.
clips-trigger-hotkey = Shortcut
clips-trigger-achievement = Achievement
clips-trigger-overlay = Overlay
clips-delete = Delete clip
settings-overlay-clips = Overlay and clips
overlay-settings = In-game overlay
overlay-settings-hint = Shows how long you have played, your friends online, and buttons for clips and screenshots over the running game. On Linux it shows in a gamescope session, such as Steam Deck game mode or Patina's own session; elsewhere a notification sums it up.
overlay-enabled = Open the overlay during games
overlay-hotkey = Overlay shortcut
overlay-hotkey-hint = Such as Alt+F9. The Home button on a controller opens it too. On Wayland, add a shortcut in your desktop settings that starts Patina with --overlay.
overlay-no-game = No game is running.
overlay-playing-for = Playing for { $time }
overlay-friends = Friends online
overlay-no-friends = No friends online
overlay-save-clip = Save clip
overlay-clip-saved = Clip saved
overlay-screenshot = Take screenshot
overlay-close = Close
overlay-injection = Draw the overlay inside the game
overlay-injection-hint = For games in exclusive fullscreen, where no window can show above them. Patina loads its overlay into the game while it runs. Only for this game, and only games without anti-cheat.
overlay-injection-anti-cheat = { $name } protects this game, so Patina never draws inside it. The overlay window or a notification shows instead.
store-plugin = Plugin
settings-plugins = Plugins
plugins-hint = Plugins add library sources and metadata providers. A plugin runs sandboxed: it reads no file on this computer and reaches only the websites you approve. Install one from a folder that holds plugin.json and plugin.wasm.
plugins-install = Install from a folder
plugins-empty-title = No plugins
plugins-empty-description = Plugins you install show here, off until you approve what they may reach.
plugins-kind-library-source = Library source
plugins-kind-metadata-provider = Metadata provider
plugins-remove = Remove { $name }
plugins-needs-approval = Needs your approval
plugins-review = Review permissions
plugins-enabled = Turned on
plugins-last-error = Last run failed: { $error }
plugins-approve-title = Allow { $name }?
plugins-approve-hint = The plugin runs only with what is listed here. An update that asks for more turns it off until you approve again.
plugins-no-access = It reaches no website and launches nothing.
plugins-hosts = Websites it may reach
plugins-launch-schemes = Links its games may open
plugins-approve = Allow and turn on
section-mods = Mods
mods-hint = Patina shows the enabled mods to the game when it starts it; the game folder is never changed. While mods are on, files the game writes in its folder are kept with the mod profile.
mods-empty = No mods yet
mods-empty-hint = Add a mod from a .zip or .7z file you downloaded.
mods-add = Add mod
mods-pick = Choose file
mods-archive = Mod archive
mods-subfolder = Game folder for the mod
mods-subfolder-hint = Leave empty when the archive mirrors the game folder. Some games load mods from a folder such as Data.
mods-files = { $count ->
    [one] 1 file
   *[other] { $count } files
}
mods-overrides = { $count ->
    [one] Overrides 1 file
   *[other] Overrides { $count } files
}
mods-overridden = { $count ->
    [one] 1 file overridden by a later mod
   *[other] { $count } files overridden by later mods
}
mods-move-up = Load earlier
mods-move-down = Load later
mods-remove = Remove { $name }
mods-profile = Mod profile
mods-profile-new = New profile
mods-profile-rename = Rename profile
mods-profile-delete = Delete profile
mods-profile-name = Profile name
mods-conflicts = { $count ->
    [one] 1 file comes from several mods
   *[other] { $count } files come from several mods
}
mods-conflict-line = { $path }: from { $name }
mods-steam-hint = Steam starts this game. To play it with its mods, paste this into the game's launch options in Steam (Properties, General).
mods-copy = Copy
mods-copied = Copied
mods-not-installed = Install the game to add mods.
mods-emulated = Patina adds mods to Switch games with a title id (Eden, Ryubing, Citron) and texture packs to PS2 games (PCSX2).
mods-store-client = Another store's app starts this game, so Patina cannot apply mods to it.
mods-anti-cheat = This game uses anti-cheat. Patina does not apply mods to it: changed game files can get an account banned.
mods-unsupported = This system does not let Patina show mods to games. On Linux, user namespaces must be allowed. On Windows, reinstall Patina to restore its mod files.
mods-browse-modio = Browse mod.io
metadata-modio-help = Find and install mods from mod.io on game pages. Uses your own read-only API key.
modio-title = Mods on mod.io
modio-no-key = mod.io needs a key
modio-no-key-hint = Patina finds mods on mod.io with your linked Depot's key, or with your own, saved in the system keyring.
modio-open-settings = Open settings
modio-no-game = This game is not on mod.io
modio-no-game-hint = No game on mod.io has this name. You can still add mods from files.
modio-pick-game = Pick this game on mod.io:
modio-search = Search mods for { $game }
modio-search-action = Search
modio-no-results = No mods found
modio-downloads = { $count ->
    [one] 1 download
   *[other] { $count } downloads
}
modio-installed = Installed
modio-page = Page
modio-open-page = Open the mod.io page of { $name }
modio-install = Install
modio-update = Update
nexus-signed-in-as = Signed in as { $name }
nexus-premium = Premium
nexus-sign-in = Sign in
nexus-sign-out = Sign out
nexus-sign-in-hint = Sign in to install mods with the "Mod manager download" button on Nexus Mods.
nexus-sign-in-waiting = Finish signing in in your browser.
nexus-download-hint = On a mod's Files tab, choose "Mod manager download": Patina installs the file here.
nexus-open = Open { $game } on Nexus Mods
nexus-no-game = This game is not on Nexus Mods.
nexus-pick-game = Pick this game on Nexus Mods:
mods-hint-emulated = Patina puts the enabled mods in the emulator's mod folder for this game when it starts it, in a folder named Patina. Mods apply with emulators Patina installed.
mods-cheats-hint = Cheats are off until you turn them on, and never apply in netplay. In Eden and Citron, also turn the cheat on in the game's properties.
mods-cheat = Cheat
mods-add-emulated-hint = Choose a .zip or .7z with romfs, exefs or cheats folders for Switch games, or texture replacements for PS2 games.
modpacks-title = Modpacks
modpacks-share = Share this profile
modpacks-empty = No modpacks yet
modpacks-empty-hint = Share your mod profile so people on this Depot can install the same mods in the same order.
modpacks-positive = Recommended
modpacks-negative = Not recommended
modpacks-by = By { $name }
modpacks-mod-count = { $count ->
    [one] 1 mod
   *[other] { $count } mods
}
modpacks-game-version = Game { $version }
modpacks-view = View
modpacks-details = Modpack
modpacks-install = Install
modpacks-install-hint = Patina downloads each mod from mod.io or Nexus Mods with your own accounts and adds a profile with the modpack's load order.
modpacks-rate-up = Recommend ({ $count })
modpacks-rate-down = Not for me ({ $count })
modpacks-delete = Delete modpack
modpacks-mods = { $count ->
    [one] 1 mod, in load order
   *[other] { $count } mods, in load order
}
modpacks-mod-off = Off
modpacks-comments = { $count ->
    [0] Comments
    [one] 1 comment
   *[other] { $count } comments
}
modpacks-installed = Installed { $count } mods in the profile { $profile }.
modpacks-to-open-hint = Nexus Mods lets only Premium accounts download without its website. Open each mod and choose "Mod manager download": Patina adds it here.
modpacks-open-nexus = Open on Nexus Mods
modpacks-failed = { $name }: { $reason }
modpacks-share-title = Share this profile
modpacks-share-hint = { $count ->
    [one] Shares 1 mod by its mod.io or Nexus Mods page, never the files.
   *[other] Shares { $count } mods by their mod.io or Nexus Mods pages, never the files.
}
modpacks-left-out = Added from a file, so not shared: { $names }
modpacks-nothing-to-share = Nothing to share
modpacks-nothing-to-share-hint = Install mods from mod.io or Nexus Mods in this profile to share it. Mods added from a file cannot be shared.
modpacks-replaces = Publish as
modpacks-new = A new modpack
modpacks-name = Name
modpacks-description = Description
modpacks-config-files = Config files
modpacks-config-files-hint = Text files from the game folder, such as .ini files, that the modpack puts in place.
modpacks-add-config = Add config files
modpacks-remove-config = Remove this file
modpacks-pick-config = Choose config files
modpacks-publish = Share

## Shared emulator data on the game page
section-emulator-data = Emulator data
emulator-data-hardware = { $emulator } on this computer: { $preset }, { $gpu }
emulator-data-gpu-unknown = GPU unknown
emulator-data-preset-steam_deck = Steam Deck
emulator-data-preset-low_end = Low-end PC
emulator-data-preset-high_end = High-end PC
emulator-data-preset-any = Any computer
emulator-data-by = Shared by { $name }
emulator-data-system-copy = This emulator was installed outside Patina, so Patina leaves its files alone. Install it from Settings to share caches and settings.
emulator-data-cache-title = Shader cache
emulator-data-cache-share = Share my cache
emulator-data-cache-shared = Your cache is on the Depot.
emulator-data-cache-restore = Put my cache back
emulator-data-cache-unsupported = This emulator keeps no shader cache per game.
emulator-data-cache-local = Your cache: { $size }
emulator-data-cache-local-empty = No cache yet. Play the game once to build one.
emulator-data-cache-gpu-specific = For your GPU only
emulator-data-cache-empty = No shared caches yet
emulator-data-cache-empty-hint = Nobody has shared a cache built with version { $version } that works with your GPU.
emulator-data-cache-mine = Your cache
emulator-data-cache-any-gpu = Any GPU
emulator-data-cache-delete = Delete this cache
emulator-data-cache-install = Download
emulator-data-cache-installed = Installed. Your previous cache was backed up.
emulator-data-settings-title = Emulator settings
emulator-data-settings-share = Share settings
emulator-data-settings-edit = Edit settings
emulator-data-settings-delete = Delete these settings
emulator-data-settings-unsupported = Patina cannot change this emulator's settings per game.
emulator-data-settings-active = Using { $title }
emulator-data-settings-active-hint = Turned on { $when }. They apply while this game runs, then your own settings come back.
emulator-data-settings-turn-off = Turn off
emulator-data-settings-empty = No shared settings yet
emulator-data-settings-empty-hint = Share the settings that work for you, so others start from them.
emulator-data-settings-mine = Your settings
emulator-data-settings-use = Use these
emulator-data-settings-in-use = In use
emulator-data-rate-up = Works well, { $count } so far
emulator-data-rate-down = Does not work, { $count } so far
emulator-data-settings-form-hint = Write the settings as in the emulator's settings file: a [section] line, then key = value lines. Add a variant per kind of computer if they differ.
emulator-data-settings-name = Name
emulator-data-settings-notes = Notes
emulator-data-settings-variant = Variant
emulator-data-settings-preset = Computer
emulator-data-settings-values = Settings
emulator-data-settings-values-placeholder = [Renderer]
    resolution_setup = 3
emulator-data-settings-remove-variant = Remove this variant
emulator-data-settings-add-variant = Add a variant
emulator-data-settings-duplicate-preset = Each kind of computer can have one variant only.
emulator-data-settings-save = Save
emulator-data-settings-publish = Share

## Performance on the game page and in settings
section-performance = Performance
performance-can-run = Can I run it?
performance-can-run-unknown = No published requirements to compare this computer with.
performance-can-run-part = Part
performance-can-run-minimum = Minimum
performance-can-run-recommended = Recommended
performance-can-run-mine = This computer
performance-can-run-from-steam = From the game's Steam page. Only memory is checked; compare the processor and graphics yourself.
performance-can-run-from-emulator = What { $emulator } asks for. Needs differ a lot from game to game.
performance-can-run-open-source = Open the list
performance-status-recommended = Recommended
performance-status-minimum = Minimum
performance-status-below = Below minimum
performance-status-unknown = Not checked
performance-part-os = System
performance-part-processor = Processor
performance-part-memory = Memory
performance-part-graphics = Graphics
performance-part-storage = Storage
performance-part-threads = CPU threads
performance-part-instruction_set = Instruction set
performance-part-other = Other
performance-reports = Session reports
performance-reports-empty = No session reports yet
performance-reports-empty-hint = Play for a minute or more and a report appears here.
performance-reports-off-hint = Turn on session reports in Settings, and install MangoHud if you have none.
performance-reports-open-settings = Open settings
performance-reports-earlier = Reports
performance-report-when = { $when }, { $minutes } min
performance-report-delete = Delete this report
performance-report-share = Share
performance-report-shared = Shared
performance-report-summary = { $average } FPS average, { $low } FPS 1% low
performance-average = Average FPS
performance-low = 1% low FPS
performance-stutters = Stutters
performance-hottest = Hottest CPU / GPU
performance-temperature = { $degrees } °C
performance-fps = { $fps } FPS
performance-chart-label = Frame rate over the session, from { $low } to { $peak } FPS
performance-chart-point = { $fps } FPS at { $minutes } min
performance-chart-start = Start
performance-chart-average = Dashed line: { $fps } FPS average
performance-chart-end = { $minutes } min
performance-community = On other computers
performance-community-empty = No shared reports yet
performance-community-empty-hint = Share a session report to show others how the game runs for you.
performance-community-with-settings = { $device }, { $settings } settings
performance-community-count = { $count ->
    [one] 1 report
   *[other] { $count } reports
}
performance-settings = Performance
performance-settings-hint = MangoHud shows the frame rate in games Patina starts and logs each session for a report on the game page. It is loaded into the game, so leave it off for games that refuse it.
performance-mangohud-system = MangoHud is installed on this system.
performance-mangohud-patina = Patina's MangoHud { $version } is installed.
performance-mangohud-missing = MangoHud is not installed.
performance-mangohud-install = Install MangoHud { $version }
performance-overlay = Show the frame rate overlay
performance-overlay-hint = FPS, frame time, CPU, GPU, memory and temperatures over the game.
performance-reports-setting = Keep session reports
performance-reports-setting-hint = Logs every frame while you play, then keeps a summary and deletes the log.

## Badges, levels and goals
progression-title = Level and badges
progression-level = Level { $level }
progression-xp = { $xp } / { $needed } XP
progression-to-next = Progress to level { $level }
progression-today = Today: { $xp } of { $cap } XP from play. Sessions with cheats or paused tracking earn nothing.
progression-no-badges = No badges yet.
badge-tier = Tier { $tier }
badge-complete = Every tier reached.
badge-retro_beaten = Retro finisher
badge-retro_beaten-next = Beat { $target } console games
badge-platforms_played = Globetrotter
badge-platforms_played-next = Play on { $target } platforms
badge-played_together = Better together
badge-played_together-next = Play { $target } hours with friends
badge-games_beaten = Completionist
badge-games_beaten-next = Beat { $target } games
badge-hours_played = Dedicated
badge-hours_played-next = Play { $target } hours
goals-title = Goals
goals-empty = No goals yet
goals-empty-hint = Set a goal such as beating 12 games this year.
goal-add = Add a goal
goal-delete = Delete this goal
goal-kind = Goal
goal-kind-beat_games = Beat games
goal-kind-play_hours = Play hours
goal-kind-play_new_games = Try new games
goal-target = How many
goal-period = When
goal-period-year = This year
goal-period-month = This month
goal-period-custom = Choose dates
goal-from = From
goal-to = To
goal-beat_games = Beat { $target } games
goal-play_hours = Play { $target } hours
goal-play_new_games = Try { $target } new games
goal-progress = { $progress } / { $target }
goal-dates = { $start } to { $end }
recap-goals = { $done } of { $count } goals reached

## Launch scripts
launch-scripts = Scripts
launch-scripts-help = Programs this computer runs around the game, such as one that changes the display. They stay on this computer: they are never backed up, shared or taken from the Depot.
launch-script-before = Before the game starts
launch-script-before-help = Patina waits for it, up to two minutes. If it fails, the game does not start.
launch-script-after = After the game stops
launch-script-after-help = Runs once the game has closed, up to two minutes.
launch-script-program = Program
launch-script-none = No script
launch-script-pick = Choose a program
launch-script-clear = Remove this script
launch-scripts-saved = Scripts saved.

## Controller combos
combo-title = Controller combos
combo-description = Buttons held together in emulated games. PCSX2 and RetroArch installed by Patina save, load and take screenshots; every emulator quits when the quit combo is held for a second.
combo-quit = Quit the game
combo-save_state = Save a state
combo-load_state = Load a state
combo-screenshot = Take a screenshot
combo-button = Button { $number }
combo-button-none = None
combo-off = Off.
combo-needs-two = Choose a second button.
combo-help = A combo cannot be part of another, so Select and Start cannot also start a three-button combo.
combo-game-own = Use combos for this game
combo-game-own-hint = Otherwise the combos in Settings, Emulators apply.
pad-button-back = Select
pad-button-start = Start
pad-button-guide = Home
pad-button-south = A (bottom)
pad-button-east = B (right)
pad-button-west = X (left)
pad-button-north = Y (top)
pad-button-left_shoulder = L1
pad-button-right_shoulder = R1
pad-button-left_trigger = L2
pad-button-right_trigger = R2
pad-button-left_stick = L3
pad-button-right_stick = R3
pad-button-dpad_up = D-pad up
pad-button-dpad_down = D-pad down
pad-button-dpad_left = D-pad left
pad-button-dpad_right = D-pad right

## Controller remapping
section-controller = Controller
remap-problem-no_uinput_access = Patina cannot create a virtual controller here. Install your distribution's Steam controller rules (steam-devices) or allow your user to write /dev/uinput, then restart Patina.
remap-problem-no_driver_chosen = Remapping on Windows needs a virtual gamepad driver. Choose one in Settings.
remap-problem-driver_missing = ViGEmBus is chosen but not answering. Install it, then restart Patina.
remap-problem-not_this_platform = Remapping is not available on this system.
remap-open-settings = Open settings
remap-no-pads = No controller is connected.
remap-windows-both-pads = Windows still shows games your real controller beside the virtual one. If a game reads both, pick the second controller in it, or hide the real one with HidHide.
remap-default-title = My layout
remap-set-default = Default
remap-set-numbered = Set { $number }
remap-empty = No layout for this game
remap-empty-hint = A layout changes what each button does while Patina runs the game, with action sets, gyro and keyboard shortcuts.
remap-create = Create a layout
remap-title = Layout name
remap-enabled = Use while playing
remap-set = Action set
remap-set-name = Set name
remap-set-add = Add a set
remap-set-remove = Remove this set
remap-bindings = Buttons
remap-bindings-hint = Buttons not listed keep their own meaning. The first set is active when the game starts.
remap-binding-add = Change a button
remap-binding-remove = Reset this button
remap-from = Button
remap-to = Does
remap-kind-button = Another button
remap-kind-keys = Keyboard keys
remap-kind-mouse = A mouse button
remap-kind-action_set = Switch set
remap-kind-disabled = Nothing
remap-target-button = Button
remap-target-mouse = Mouse button
remap-target-set = Set
remap-set-held = Only while held
remap-key = Key { $number }
remap-mouse-left = Left
remap-mouse-right = Right
remap-mouse-middle = Middle
remap-key-escape = Escape
remap-key-enter = Enter
remap-key-space = Space
remap-key-tab = Tab
remap-key-backspace = Backspace
remap-key-up = Up arrow
remap-key-down = Down arrow
remap-key-left = Left arrow
remap-key-right = Right arrow
remap-key-left_shift = Shift
remap-key-left_ctrl = Ctrl
remap-key-left_alt = Alt
remap-key-page_up = Page up
remap-key-page_down = Page down
remap-key-home = Home
remap-key-end = End
remap-key-insert = Insert
remap-key-delete = Delete
remap-gyro = Gyro
remap-gyro-mode = Turning the controller
remap-gyro-off = Does nothing
remap-gyro-mouse = Moves the mouse
remap-gyro-right_stick = Moves the right stick
remap-gyro-sensitivity = Sensitivity
remap-gyro-hold = Works
remap-gyro-always = Always
remap-gyro-invert = Invert up and down
remap-share = Share on the Depot
remap-share-hint = Everyone on your Depot can use and rate it. Save your changes first.
remap-share-notes = Notes
remap-delete = Delete layout
remap-shared = Shared layouts
remap-shared-empty = Nobody has shared a layout for this game yet.
remap-shared-mine = Shared by you
remap-shared-by = By { $name }
remap-shared-use = Use
remap-shared-delete = Delete from the Depot
controller-family-xbox = Xbox
controller-family-play_station = PlayStation
controller-family-nintendo = Nintendo
controller-family-steam_deck = Steam Deck
controller-family-other = Other controller
gamepad-driver = Virtual gamepad
gamepad-driver-label = Driver for controller remapping
gamepad-driver-hint = ViGEmBus is no longer maintained by its authors; install it yourself if you want remapping. With none, layouts are not applied.
gamepad-driver-none = None
gamepad-driver-vigem = ViGEmBus

## Multiple versions
section-versions = Versions
versions-only-one = One copy is installed.
versions-play = Copy to play
versions-play-hint = Play starts this copy. Saves kept outside the game folder are shared by every copy.
versions-play-default = The main copy
versions-depot = Other builds on the Depot
versions-depot-empty = The Depot keeps no older build of this game.
versions-unnamed = Unnamed build
versions-install = Install this version
versions-queued = Added to downloads. It installs beside the main copy and is never updated.

## What to play
picker-open = What should I play?
picker-title = What should I play?
picker-mood = Mood
picker-mood-relaxed = Relaxed
picker-mood-intense = Intense
picker-mood-story = Story
picker-mood-competitive = Competitive
picker-time = Time available
picker-time-any = No limit
picker-time-minutes = { $minutes ->
    [120] 2 hours
   *[other] { $minutes } minutes
}
picker-players = Players
picker-players-any = Anyone
picker-players-solo = Solo
picker-players-together = Together
picker-suggest = Suggest games
picker-reroll = Reroll
picker-not-tonight = Not tonight
picker-empty-title = Nothing fits
picker-empty-description = Try another mood or more time. Beaten and abandoned games are left out.
picker-reason-fits_mood = Fits the mood
picker-reason-fits_time = About { $minutes } min a session
picker-reason-playing = Playing
picker-reason-backlog = In your backlog
picker-reason-installed = Installed
roulette-open = Backlog roulette
roulette-title = Backlog roulette
roulette-description = A random game from your backlog: games marked backlog, else games you have barely played.
roulette-spin = Spin
roulette-spin-again = Spin again
roulette-empty-title = The backlog is empty
roulette-empty-description = Every game has been played or finished. Mark games as backlog on their page.
home-short-sessions = I have { $minutes } minutes
home-quick = Quick sessions, { $minutes } minutes or less
filter-short-sessions = Sessions of { $minutes } min or less

## Quick resume
quick-resume-saved = Saved { $when }
quick-resume-delete = Delete the quick-resume state

## ROM patches
section-rom-patches = Patches
rom-patches-description = Fan translations and romhacks in IPS, BPS, UPS or xdelta. Patina plays a patched copy and never changes your game file.
rom-patches-empty = No patch attached
rom-patches-play = Version to play
rom-patches-original = The original game
rom-patches-add = Add a patch
rom-patches-filter = ROM patches
rom-patches-added = Added { $date }
rom-patches-delete = Remove { $name }
error-wrong_base_rom = This patch is for a different version of the game. Find the patch for your copy, or the copy the patch needs.

## Display filters
display-filters = Display filters
display-filters-description = A look for each platform's games in RetroArch: sharp pixels, a CRT television or a handheld screen, with an optional frame around the picture. Each game can turn it off.
display-filters-needs-retroarch = Install RetroArch from Patina to use display filters.
display-filters-pack-installed = Shaders installed
display-filters-pack-install = Download the shaders, about 55 MB
display-filters-preset-for = Display filter for { $platform }
display-filters-frame = Frame
display-preset-none = None
display-preset-sharp = Sharp
display-preset-crt = CRT
display-preset-handheld_lcd = Handheld LCD
display-filter-game = { $preset } filter
display-filter-game-hint = Set for every { $platform } game in Emulators settings.

section-save-states = Save states with friends
save-states-description = Send one of your save states to a friend, or pick up where a friend left off. A received state goes into a free slot and never replaces yours.
save-states-unsupported = Sharing save states works with RetroArch and PCSX2 installed by Patina.
save-states-none-local = You have no save states for this game yet. Save one in the emulator to send it.
save-states-no-friends = Add a friend on the Depot to send them save states.
save-states-file = Save state
save-states-friend = Friend
save-states-note = Note
save-states-note-placeholder = Where you are in the game
save-states-send = Send to friend
save-states-sent = Sent.
save-states-received = Received
save-states-empty = No save states from friends for this game
save-states-from = From { $name }
save-states-to = To { $name }
save-states-use = Use state
save-states-installed = Saved as { $file }. Load it from the emulator's state slots.
save-states-delete = Remove the state from { $name }
save-states-take-back = Take back the state sent to { $name }
save-states-sent-list = Sent
save-states-other-emulator = Made in another emulator: it cannot be used here.
save-states-other-version = Made with emulator version { $version }, which differs from yours. It may not load.
save-states-other-rom = Made with a different game file. It may not load.
notification-save-state = { $name } sent you a save state for { $title }

section-scans = Box art and manual
scans-description = What ScreenScraper has for { $title }. Open a scan to look at it or use it as the game's art.
scans-unsupported = Box art and manuals come from ScreenScraper for ROM files on the consoles it covers.
scans-not-configured = The Depot owner has not set up ScreenScraper, so box art and manuals are off.
scans-not-found = ScreenScraper does not know this game file
scans-none = ScreenScraper has no box art or manual for { $title }
scans-unavailable-quota_reached = The Depot used its ScreenScraper requests for today.
scans-unavailable-closed = ScreenScraper is not answering now.
scans-unavailable-refused = ScreenScraper refused the Depot's account. Ask the Depot owner to check it.
scans-image-missing = This scan is not available
scans-item = { $kind } ({ $region })
scans-open-manual = Open manual ({ $region })
manual-previous = Previous page
manual-next = Next page
manual-page-of = Page { $page } of { $count }
manual-page = Manual page { $page }
manual-page-error = This page could not be drawn. Try another page, or open the manual outside Patina.
manual-zoom-in = Zoom in
manual-zoom-out = Zoom out
manual-open-outside = Open in another app
manual-empty = This manual has no pages.
scans-use-cover = Use as cover
scans-use-logo = Use as logo
scans-kind-box_front = Box front
scans-kind-box_back = Box back
scans-kind-box_side = Box spine
scans-kind-box3d = 3D box
scans-kind-box_texture = Unfolded box
scans-kind-box_scan = Box scan
scans-kind-support_scan = Cartridge or disc scan
scans-kind-support_texture = Cartridge or disc label
scans-kind-manual = Manual
scans-kind-wheel = Logo

section-ports = Native port
ports-available = Native port available
ports-description = A PC version built by a decompilation project. It runs your own copy: it reads the ROM you already have, and Patina never downloads game data for it.
ports-turned-off = Installing ports is off.
ports-open-settings = Turn it on in Emulators settings
ports-no-rom = Add the game's ROM to your library to install a port.
ports-not-here = The project publishes no build for this system.
ports-install = Install
ports-update = Update
ports-uninstall = Uninstall
ports-installed = Version { $version }, installed { $date }
ports-pick-rom = On its first start the port asks for your ROM. Pick this file:
ports-setting-heading = Native ports
ports-setting = Install native ports
ports-setting-help = Downloads ports from their projects' official GitHub releases, checked against the checksum GitHub publishes, and gives them your own ROM. Play then starts the port; switch back in the game's versions.

settings-streaming = Streaming
sunshine-heading = Sunshine and Moonlight
sunshine-description = Add your installed games to Sunshine on this PC, so Moonlight on a Steam Deck, phone or TV lists them. Each one starts through Patina, so playtime counts here. Your other Sunshine apps stay as they are.
sunshine-not-found = Sunshine is not installed on this PC
sunshine-registered = { $count ->
    [one] One game registered
   *[other] { $count } games registered
}
sunshine-register = Register installed games
sunshine-unregister = Remove Patina's games
sunshine-restart-hint = Register again after installing games. If Moonlight does not show the change, restart Sunshine.

wake-heading = Wake your PCs
wake-description = Turn on another of your PCs before streaming from it or installing on it. The Depot sends the wake signal, so it must be on that PC's network, with Wake-on-LAN turned on in the Depot and in the PC's firmware.
wake-empty = No other PC of yours has reported to the Depot
wake-action = Wake
wake-unavailable = Wake-on-LAN is off on the Depot or this PC has not reported its adapters
wake-sent = Wake signal sent. The PC may take a minute to start.

obs-heading = OBS
obs-description = Switch OBS to a scene when a game starts and to another when it ends. Turn on the WebSocket server in OBS under Tools, WebSocket Server Settings.
obs-enabled = Switch scenes with games
obs-address = WebSocket address
obs-address-hint = Usually ws://127.0.0.1:4455, or the streaming PC's address.
obs-password = WebSocket password
obs-password-hint = Kept in your system keyring.
obs-password-saved = Password saved
obs-password-remove = Remove password
obs-load-scenes = Load scenes
obs-connected = { $count ->
    [one] Connected: one scene
   *[other] Connected: { $count } scenes
}
obs-scene-none = Leave the scene alone
obs-game-scene = Scene while playing
obs-idle-scene = Scene after playing
now-playing-file = Write the current game to a file
now-playing-file-hint = Point an OBS text source at this file, with Read from file, to show what you play. It is empty when no game runs.

downloads-space-heading = Space after the queue
downloads-space-after = { $queued } to write, { $free } free afterwards
downloads-space-short = Short by { $missing }: free up space or move a download to another drive

section-storage = Storage
storage-not-movable = This copy is not in a Patina library folder, so Patina does not move it.
storage-no-other-folder = Add another library folder, on another drive, to move games there.
storage-move-to = Move to
storage-folder-free = { $path } ({ $free } free)
storage-move = Move
storage-moving = Moving. A move to another drive copies every file and checks it before removing the original.
storage-moved = Moved.
storage-suggestions-heading = Hot and cold drives
storage-suggestions-description = Games you played in the last two weeks run better from a solid-state drive, and games left alone for three months can wait on a hard drive.
storage-suggestions-empty = Every game is on a good drive
storage-suggestions-empty-description = Suggestions need library folders on both a solid-state drive and a hard drive.
storage-reason-played_lately = Played lately, on a hard drive
storage-reason-not_played_lately = Not played for months, on a solid-state drive
storage-never-played = Never played
storage-last-played = Last played { $when }
storage-to = To { $path }
storage-archive-in = Archive in
storage-archive-hint = Uninstalls the game into a compressed file in this folder. Restoring needs no download.
storage-archive = Archive
storage-archiving = Archiving. The archive is checked against the game folder before the folder is removed.
storage-archived = Archived on { $date }: { $size } (the game takes { $full }).
storage-restore = Restore
storage-restoring = Restoring and checking the game's files.
storage-delete-archive = Delete archive
storage-delete-archive-confirm = The game will need a new download or install once its archive is gone.
storage-copy-hint = Copy the game to a USB drive or network share with a checksum for every file, to install it on another PC.
storage-copy-to-drive = Copy to a drive
storage-copying = Copying and checking every file.
storage-copied = Copied to { $path }.
drive-heading = Install from a drive
drive-description = Choose a game folder that Patina copied to a USB drive or network share. Every file is checked before the game joins your library.
drive-choose = Choose a game folder
drive-files = { $count ->
    [one] one file, { $size }
   *[other] { $count } files, { $size }
}
drive-already-installed = Already installed
drive-install-in = Install in
drive-no-library-folder = Add a library folder first.
drive-installing = Copying and checking every file.
drive-installed = Installed. The game is in your library.
section-system = Display and power
system-description = Applied when the game starts and put back when it ends.
system-unavailable = This computer does not let Patina change the display or power profile. On Linux that needs KDE Plasma for the display and power-profiles-daemon for power.
system-mode = Resolution and refresh rate
system-mode-keep = Keep the current mode
system-mode-option = { $width } by { $height }, { $refresh } Hz
system-hdr = HDR
system-hdr-keep = Leave HDR as it is
system-hdr-on = Turn HDR on
system-hdr-off = Turn HDR off
system-power = Performance power profile
system-power-hint = Switches to the performance profile while the game runs, then back to the one you had.
system-power-limit = Power limit
system-power-limit-hint = Sets the graphics power cap (TDP on handhelds) while this game runs, then puts it back.
system-power-limit-keep = Leave it as it is
system-fps-limit-hint = Through MangoHud, which then loads into this game. Change it during play from the quick menu.
overlay-save-state = Save state
overlay-load-state = Load state
overlay-state-saved = State saved.
overlay-state-loaded = State loaded.
overlay-performance-power = Performance power profile
overlay-performance-power-hint = Until the game ends, then back to the profile you had.
overlay-fps-limit = Frame rate cap
overlay-fps-limit-off = No cap
overlay-fps-limit-value = { $fps } FPS
overlay-hud = Performance overlay
overlay-hud-default = As in Settings
overlay-hud-hidden = Hidden
overlay-hud-fps-only = Frame rate only
overlay-hud-compact = Compact bar
overlay-hud-detailed = Detailed
overlay-hud-full = Everything
overlay-power-limit = Power limit
overlay-power-limit-hint = Now { $watts } W. Lower saves battery and heat, higher allows more speed.
overlay-power-limit-default = As before the game
overlay-power-limit-value = { $watts } W
overlay-resolution-scale = Resolution scale
overlay-resolution-scale-hint = Used the next time you start the game.
overlay-resolution-scale-default = As the emulator is set
overlay-resolution-scale-value = { $scale }x native
overlay-quit = Quit game
overlay-quit-confirm = Quit now
section-soundtrack = Soundtrack
soundtrack-empty = No soundtrack found. Patina looks for a soundtrack folder in the game, for Steam soundtrack downloads and, for a Depot game, in its folder on the Depot.
soundtrack-play = Play
soundtrack-pause = Pause
soundtrack-previous = Previous track
soundtrack-next = Next track
soundtrack-progress = Track progress
soundtrack-cannot-play = This track cannot play here. Try another one.
section-speedrun = Speedrun timer
speedrun-settings = Speedrun timer
speedrun-hotkey = Start or split shortcut
speedrun-hotkey-hint = Works while you play, for the game whose timer is open or the game running. Leave it empty to turn it off.
speedrun-empty = Make splits for this game, or import a LiveSplit splits file.
speedrun-category = Category
speedrun-split-names = Splits
speedrun-split-names-hint = One split per line, in order.
speedrun-create = Make splits
speedrun-import = Import splits file
speedrun-splits-files = Splits files
speedrun-time = Timer
speedrun-attempts = { $category }, { $count ->
    [one] one attempt
   *[other] { $count } attempts
}
speedrun-start = Start
speedrun-split = Split
speedrun-pause = Pause
speedrun-resume = Resume
speedrun-undo = Undo split
speedrun-skip = Skip split
speedrun-reset = Reset
speedrun-split-column = Split
speedrun-delta-column = Against best
speedrun-best-column = Time
speedrun-replace = Replace splits
speedrun-game-time = Game time { $time }
autosplit-title = Auto-splitter
autosplit-hint = A LiveSplit auto-splitter starts, splits and resets the timer for you while the game runs. It cannot open files or use the network, and it only sees the game's own processes and the ones you allow.
autosplit-pick = Pick an auto-splitter
autosplit-replace = Replace auto-splitter
autosplit-remove = Remove auto-splitter
autosplit-files = Auto-splitters
autosplit-status-running = Running
autosplit-status-stopped = Stopped, start the game again
autosplit-status-idle = Starts with the game
autosplit-asked = Processes the auto-splitter asked for
autosplit-asked-hint = The auto-splitter wants to read these programs. Allow one only if it is part of the game, an emulator for example.
autosplit-allow = Allow
autosplit-allowed = Allowed programs
autosplit-disallow = Stop allowing
autosplit-file-setting = { $name }: this setting needs a file, which auto-splitters cannot open in Patina.
editor-open = Edit
editor-title = Edit screenshot
editor-tools = Editing tools
editor-crop = Crop
editor-box = Box
editor-pen = Draw
editor-blur = Blur
editor-undo = Undo
editor-save = Save as new picture
editor-canvas = Screenshot being edited
editor-not-ready = The picture is not ready yet.
editor-hint-crop = Drag over the part to keep.
editor-hint-box = Drag to outline an area.
editor-hint-pen = Drag to draw.
editor-hint-blur = Drag over names, chat or anything to hide.
section-multiplayer = Multiplayer and series
play-modes = Ways to play together
play-mode-solo = Single player only.
play-badge-local_coop = Local co-op
play-badge-local_versus = Local versus
play-badge-split_screen = Split screen
play-badge-online_coop = Online co-op
play-badge-online = Online
play-badge-lan = LAN
play-badge-crossplay = Crossplay
play-local-players = { $count ->
    [one] { $count } player on one PC
   *[other] Up to { $count } players on one PC
}
play-online-players = { $count ->
    [one] { $count } player online
   *[other] Up to { $count } players online
}
game-series = Series
game-other-releases = Other releases
related-remake = Remake
related-remaster = Remaster
related-port = Port
related-owned = In your library
related-native-port = Native port
related-port-installed = Installed
library-series = Series: { $series }
filter-players-label = Played together
filter-any-players = Any way to play
play-mode-local = Local co-op or versus
play-mode-split_screen = Split screen
play-mode-online = Online
play-mode-online_coop = Online co-op
play-mode-lan = LAN
game-night-title = Game night
game-night-on = Game night is on
game-night-description = Friends play on this PC: no activity or presence is recorded until it ends, and playtime only for the people seated below.
game-night-seats-hint = Choose who holds each controller. Guests need no profile and their play is not recorded.
game-night-controller = Controller { $number }: { $name }
game-night-guest = Guest
game-night-no-controllers = Connect a controller to choose who holds it.
game-night-start = Start game night
game-night-end = End game night
game-night-row = Party games
game-night-no-party-games = No installed game says it plays two or more on one PC yet.
section-prices = Price history
prices-not-found = IsThereAnyDeal does not know this game.
prices-unavailable = IsThereAnyDeal is not answering. Try again later.
prices-best-now = Best price now
prices-at-shop = At { $shop }
prices-at-shop-cut = At { $shop }, { $cut }% off
prices-lowest = Lowest ever
prices-lowest-detail = At { $shop } on { $date }
prices-no-changes = No price changes in the last two years.
prices-changes = Recent price changes
prices-date = Date
prices-shop = Shop
prices-price = Price
prices-cut = -{ $cut }%
prices-source = Prices from IsThereAnyDeal
setting-price-country = Price country
setting-price-country-help = The two-letter country code for price history, such as US or FR. Your Depot fetches prices with its own IsThereAnyDeal key.
play-mode-local_four = Four or more on one PC
play-mode-crossplay = Crossplay
series-installed = Installed
series-on-depot = On your Depot
series-owned = In your library
series-count = { $count ->
    [one] { $count } game in your library
   *[other] { $count } games in your library
}
series-empty-title = No games of this series
series-empty-description = None of your games belongs to this series now. Its details may have changed after a metadata refresh.
series-store-title = Elsewhere in the series
series-store-source = From IGDB: games of this series that are not in your library.
series-store-open = Open on IGDB
series-store-not-configured = Link a Depot with IGDB keys, or add your own in Settings, Metadata, to see the rest of the series.
series-store-unavailable = IGDB did not answer, so only your library's games show. Try again later.
prices-chart = Best price over time, from { $low } to { $high }
prices-chart-caption = Best price across shops. Point at the line for details.
prices-chart-point = { $date }: { $price } at { $shop }

# Accounts (Home and Settings, Metadata)
accounts-title = Your accounts
accounts-home-hint = Optional. Connect them to see achievements and every game you own.
accounts-hide = Hide
accounts-ready = Connected
accounts-signed-in-as = Connected as { $name }
accounts-add-key = Add a key
accounts-depot-hint = Link a Depot that has the keys, and you need none of your own.
accounts-depot-no-keys = Linked. Its owner has not set any service keys yet.
accounts-depot-services = Looks things up for you at { $services }.
accounts-steam-sign-in = Sign in with Steam
accounts-steam-hint = Your achievements and the games you own. You sign in on Steam's own page; Patina never sees your password.
accounts-steam-waiting = Finish signing in in your browser.
accounts-steam-app = Uses the account of the Steam app on this computer.
accounts-steam-needs-key = Your account is known. Reading it takes a Steam key, on your Depot or your own.
accounts-retro-hint = Achievements in retro games. With a key on your Depot, your username is enough.
accounts-retro-needs-key = { $name } is saved. Your achievements show once the Depot's owner adds a RetroAchievements key.
metadata-keys-title = Service keys
metadata-keys-help = Keys on your linked Depot are used first. Your own fill in for the rest.
metadata-key-depot = From your Depot
metadata-use-own-key = Add my own key

## Developer options

settings-developer = Developer
developer-unlock-hint = { $count ->
    [one] Press once more to unlock the developer options.
   *[other] Press { $count } more times to unlock the developer options.
}
developer-open = Open developer options
developer-show = Show developer options
developer-show-help = Turn this off to hide this page. Press the logo in About five times to bring it back.
developer-replay = Replay
settings-replay-onboarding = Replay onboarding
settings-replay-onboarding-help = Opens first-run setup again. Your library and settings stay.
developer-replay-launch = Play the opening scene
developer-replay-launch-help = The scene Patina shows when it starts.
developer-replay-launch-reduced = Turn off reduced motion to play it.
developer-replay-update = Show the update window
developer-replay-update-help = A demonstration: nothing is downloaded or installed.
developer-replay-update-title = Update demonstration
controller-test-title = Controller
controller-test-help = See which buttons and sticks Patina receives.
controller-test-start = Test the controller
controller-test-none = No controller found. Connect one and press a button.
controller-test-stop-help = Hold the right face button for a second to stop.
controller-test-sticks = Sticks: { $values }
controller-test-left-stick = Left stick
controller-test-right-stick = Right stick
controller-test-up = Up
controller-test-down = Down
controller-test-left = Left
controller-test-right = Right
controller-test-home = Home
test-title = To test
test-help = New things that need a real person, controller or account. Say what works, then copy the report to share it.
test-works = Works
test-broken = Broken
test-not-tested = Not tested
test-progress = { $done } of { $total } tested
test-copy = Copy report
test-copied = Report copied.
test-top-bar = Big Picture top bar
test-top-bar-how = Move along it with a controller. Nothing gets stuck, overlaps or is too small on your screen.
test-search-controller = Search with a controller
test-search-controller-how = In Big Picture, open the search, type a game, close the keyboard, then pick a result.
test-search-mouse = Search with a mouse
test-search-mouse-how = In Big Picture, click the search, type on your keyboard, then click a result.
test-controller-buttons = Shoulder buttons, triggers and shortcuts
test-controller-buttons-how = In Big Picture, the shoulder buttons change tab, the triggers jump between rows, and the hints at the bottom are right.
test-cursor-rest = Cursor at rest
test-cursor-rest-how = In Big Picture, touch nothing for over a minute. The cursor stops moving, and starts again with your next press.
test-sharp-pictures = Sharper pictures
test-sharp-pictures-how = Covers, backgrounds and icons look sharp on your screen, and moving stays smooth.
test-app-update = Updating Patina
test-app-update-how = Accept an update. The progress bar moves, and Patina reopens by itself in the new version.
test-steam-sign-in = Sign in with Steam
test-steam-sign-in-how = In Settings, Metadata, sign in on Steam's page. Your account then shows in Patina.
test-depot-link = Link a Depot
test-depot-link-how = Open a link made in the Depot's admin page. Patina asks you to confirm, then shows the Depot's games.
test-move-game = Move a game to another drive
test-move-game-how = After the move, the game starts and keeps its cover and background.
test-windows-install = Install and update on Windows
test-windows-install-how = Install Patina with the installer, then accept an update. Your library stays.

nav-feed = Feed
nav-my-profile = My profile
feed-title = New on the Depot
feed-description = Every game added to the Depot, newest first.
feed-added = Added { $when }
feed-everyone = Everyone on the Depot
feed-everyone-empty = Nobody else is on this Depot yet. Its owner adds people and sends them a link.
feed-is-friend = Friend
friends-group-playing = In game
friends-group-online = Online
friends-group-offline = Offline
friends-find = See everyone on the Depot
friends-search = Search friends
friends-search-none = No friend has that name.
friends-see-profile = See your profile
friends-edit-status = Edit status
person-add-picture = Add a picture
person-change-picture = Change picture
person-remove-picture = Remove picture
person-picture-unreadable = Patina cannot read this picture. Try a PNG or a JPEG.
person-retro-points = { $name } has { $points } points.
person-retro-none = No achievement in the last 30 days.
person-retro-unlock-points = { $points } points
tools-title = Tools
tools-description = From your Depot. Patina saves them in your Downloads folder and never opens them itself.
tools-open-folder = Show in folder
test-profile-picture = Profile picture
test-profile-picture-how = Open your profile from the menu with your name and add a picture. It shows in Friends, Chat and Feed, and for the others on the Depot.
test-retro-username = RetroAchievements username
test-retro-username-how = Save your username in Settings, Metadata. With a key on the Depot, your profile shows your points and latest unlocks.
test-depot-tools = Tools from the Depot
test-depot-tools-how = Put a file in the Depot's tools folder. It shows at the bottom of Downloads and saves in your Downloads folder.
action-copy-text = Copy text
recap-copy-failed = The text could not be copied.
feed-no-game = No game
tools-download = Download

# Store browse and search
search-in-library = In your library
search-in-store = In the store
search-library-none = No game in your library matches "{ $query }"
search-library-all = See all { $count } in the library
search-library-count = { $count ->
    [one] See { $count } match in your library
   *[other] See { $count } matches in your library
}
search-library-failed = Your library could not be searched.
search-title = Results for "{ $query }"
search-store-none = No store game matches "{ $query }"
search-start-title = Search your library and the store
search-start-help = Type a name in the search field at the top. Your own games come first, then everything the store has, with filters for price, genre and more.
search-start-browse = Or browse the store
browse-list-top_sellers = Best sellers
browse-list-top_sellers-help = What sells best in the store right now.
browse-list-most_played = Most played
browse-list-most_played-help = The games with the most people playing them now.
browse-list-deals = Deals
browse-list-deals-help = Every game with a lower price at the moment.
browse-list-new_releases = New releases
browse-list-new_releases-help = The latest games, newest first.
browse-list-popular_new = Popular new releases
browse-list-popular_new-help = Recent games that many people already play.
browse-list-upcoming = Upcoming
browse-list-upcoming-help = Games that are not out yet.
browse-list-top_rated = Top rated
browse-list-top_rated-help = The games players review best.
browse-list-free = Free games
browse-list-free-help = Games that cost nothing.
browse-all-games = All games
browse-all-games-help = Store games you do not own yet.
browse-unknown-tag = Tag { $id }
browse-event-live = On now, from { $from } to { $to }
browse-event-dates = From { $from } to { $to }
browse-event-over = This event is over
browse-event-over-help = It is no longer listed by the store. These games match what it was about.
browse-total = { $count ->
    [one] { $count } game
   *[other] { $count } games
}
browse-filters = Filters
browse-filters-active = Filters ({ $count })
browse-active-filters = Filters in use
browse-remove-filter = Remove filter: { $filter }
browse-clear-all = Clear all
browse-look-comfortable = Large covers
browse-look-dense = Small covers
browse-look-list = List
row-previous = Show the previous ones
row-next = Show the next ones
browse-sort-relevance = Relevance
browse-sort-released = Release date
browse-sort-reviews = Reviews
browse-sort-price_low = Lowest price
browse-sort-price_high = Highest price
browse-sort-discount = Biggest discount
browse-sort-name = Name
browse-price = Price
browse-up-to-price = Up to { $price }
browse-on-sale = On sale
browse-discount = Least discount
browse-discount-step = { $percent }% off
browse-discount-chip = At least { $percent }% off
browse-tags = Genres and tags
browse-tags-search = Search tags
browse-tags-none = No genre or tag matches "{ $text }"
browse-positive = Least positive reviews
browse-positive-step = { $percent }%
browse-positive-chip = At least { $percent }% positive
browse-show-only = Preferences
browse-deck = Steam Deck
browse-deck-help = Verified or playable on it
browse-controller = Controller support
browse-hide-owned = Hide owned games
browse-hide-ai = Hide games with AI content
browse-ownership-all = With owned games
browse-ownership-owned = Owned games only
browse-ownership-not_owned = Owned games hidden
browse-players = Ways to play
browse-years = Release year
browse-years-this = This year
browse-years-from = Since { $from }
browse-years-to = Until { $to }
browse-years-between = { $from } to { $to }
browse-stale = The store cannot be reached. These games come from an earlier visit.
browse-end = You have seen them all
browse-few-left = Few games match, and many pages had none.
browse-look-on = Keep looking
browse-empty-help = Remove a filter to see more games.
# End of store browse and search

# Discover hub
store-categories = Store categories
store-category-for-you = For you
store-category-top_sellers = Best sellers
store-category-deals = Deals
store-category-popular_new = New
store-category-upcoming = Upcoming
store-category-most_played = Most played
store-category-top_rated = Top rated
store-category-free = Free
store-category-events = Fests and sales
store-category-genres = Genres
store-category-wishlist = Wishlist
store-category-calendar = Calendar
store-category-taste = Your taste
store-genres-title = Genres and tags
store-genres-search = Search genres and tags
store-genres-none = No genre or tag matches "{ $text }"
store-genres-heading = Genres
store-tags-heading = Popular tags
store-tags-matching = Tags
store-event-live-sale = Sale on now
store-event-live-fest = Fest on now
store-event-live-next_fest = Demos on now
store-event-open = See the games
store-event-ends = Ends { $date }, { $when }
store-event-starts = Starts { $date }, { $when }
store-events-next = Sales and fests
store-events-announced = Announced
store-events-empty-title = No sale or fest is announced
store-events-empty-description = Sales and fests show here as soon as the store announces them.
discover-see-all-of = See all: { $title }
discover-deals = Deals worth a look
discover-genres = Browse by genre
discover-browse-all = Browse with filters
discover-more-to-explore = More to explore
discover-new-ready = New games are ready
discover-updated = Updated { $when }
discover-refresh-failed = The store could not be refreshed. Try again later.
discover-row-popular_new = New and popular
discover-row-most_played = Most played now
discover-row-top_rated = Top rated
discover-row-free_to_play = Free to play
discover-row-under_price = Under { $subject }
discover-row-hidden_gems = Hidden gems
test-discover-hub = Discover with a controller
test-discover-hub-how = In Big Picture, open Discover. Go through the category bar, the picks, a few rows and the endless list with the stick. Press X far down: focus goes back to the category bar. Open Genres and pick one.
test-discover-new-games = New games in Discover
test-discover-new-games-how = Leave Discover open for more than half an hour. Nothing moves on its own. When the store has changed, a New games are ready button shows, and pressing it brings them in.
test-store-browse = Browse the store with a controller
test-store-browse-how = Open Deals in Discover, scroll for a few minutes, set filters, open a game and press B. You should land on the same game.
test-store-search = Search the store
test-store-search-how = Type part of a title, then press Enter, also from the on-screen keyboard. The search page should open with your games first. Then set release years that few games match: Keep looking goes on, and focus stays with it.
test-store-age-limit = Age limits in Discover
test-store-age-limit-how = Give a profile an age limit and switch to it. Discover and the store lists should only show games within that limit, also a minute later when more games have been rated.
# End of Discover hub

launch-status-label = Starting { $title }
launch-status-seconds = { $seconds } s
launch-status-slow = This can take a minute, above all the first time.
launch-step-checking_saves = Checking for newer saves.
launch-step-preparing = Getting the game ready.
launch-step-setting_up_windows = First start: setting up what Windows games need.
launch-step-waiting_for_store = Waiting for the store app to start the game.
launch-step-preparing_shaders = Steam is preparing the game's shaders.
launch-step-waiting_for_window = The game is running. Waiting for its window.
test-launch-status = See what a starting game waits for
test-launch-status-how = Start a Windows game. A bar says what it waits for, and goes away when the game's window opens.

## Games the Depot still checks
pending-games = { $count ->
    [one] 1 game is being checked on your Depot. It joins your library by itself.
   *[other] { $count } games are being checked on your Depot. They join your library by themselves.
}
pending-game = Being checked, { $percent } %
action-show-list = Show the list
action-hide-list = Hide the list
test-pending-games = Games being checked
test-pending-games-how = Add a large game to your Depot. The Library should say it is being checked, with a percentage, then show the game by itself within a minute of the end.
test-parallel-downloads = Faster downloads
test-parallel-downloads-how = Download a game with many small files, such as Hearts of Iron IV, from a Depot on version 0.1.9 or newer. It should take minutes, not hours. Pause it, resume it, and check that it goes on from where it was and the game starts. Then start another download, cancel it and clear the list at once: no files should stay in the .patina-downloads folder of your library.
test-switch-updates = Switch updates and DLC
test-switch-updates-how = Install a Switch game that has an update and DLC in your Depot, then play it with Ryubing, and with Eden if you have it. The version shown in the game should be the newest one, and the DLC should be there.
