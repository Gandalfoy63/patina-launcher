## Navigation and shell

nav-label = Main navigation
nav-home = Home
nav-library = Library
nav-downloads = Downloads
nav-settings = Settings
search-label = Search your library
search-placeholder = Search your library
search-see-all = { $count ->
    [one] See the result for "{ $query }"
   *[other] See all { $count } results for "{ $query }"
}
search-results = Search results
search-no-results = No games match "{ $query }"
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
about-version = Patina { $version }
about-licence = Patina is free software under the GNU GPL 3.0 licence.

## Onboarding

onboarding-welcome-title = Welcome to Patina
onboarding-welcome-body = One library for your PC and console games. Patina starts with what is already installed on this computer.
action-get-started = Get started
onboarding-stores-title = Found on this computer
onboarding-stores-empty = No stores found. You can still add games from a library folder.
onboarding-folder-title = Choose a library folder
onboarding-folder-body = Games you add or download go here, sorted by platform. Pick a drive with room to grow.
onboarding-folder-none = No folder chosen
onboarding-importing = Importing
action-choose-folder = Choose another folder
action-skip-folder = Skip for now
action-finish-setup = Open my library
drive-free = { $free } free of { $total }

## Errors

error-screen = This screen could not be shown. Reload Patina to try again.
action-reload = Reload
error-title = Something went wrong
error-not_found = This item no longer exists.
error-invalid_input = Some values are not valid. Check them and try again.
error-already_running = This game is already running.
error-not_installed = Install this game to play it.
error-launch_failed = The game could not start. Check its launch options.
error-runner_missing = Install Proton or Wine in Settings to run Windows games.
error-emulator_missing = Set up an emulator for this platform first.
error-network = Patina could not reach the network. Check your connection and try again.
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
system-files-help = Dump these from your own console. Patina never downloads them.
system-files-own-copy = Your installed copy keeps its own keys, firmware and BIOS.
system-file-switch_keys = Product keys
system-file-switch_firmware = Firmware
system-file-ps2_bios = BIOS
system-file-present = Imported
system-file-missing = Missing

## Metadata

settings-metadata = Metadata
metadata-description = Patina fills in missing descriptions, genres and artwork. The Steam store and libretro need no account; IGDB and SteamGridDB need a free key, kept in your system keyring.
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
