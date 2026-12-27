## Navigation and shell

nav-label = Navigation principale
nav-home = Accueil
nav-library = Bibliothèque
nav-downloads = Téléchargements
nav-settings = Paramètres
search-label = Rechercher dans votre bibliothèque et la boutique
search-placeholder = Rechercher dans votre bibliothèque et la boutique
search-short = Rechercher
search-see-all = Voir tous les résultats pour « { $query } »
search-results = Résultats de recherche
action-scan = Analyser la bibliothèque
action-scanning = Analyse en cours
scan-done = { $added ->
    [0] La bibliothèque est à jour
    [one] { $added } jeu ajouté
   *[other] { $added } jeux ajoutés
}
scan-done-with-errors = { $added } ajoutés. { $failed ->
    [one] { $failed } source n'a pas pu être lue
   *[other] { $failed } sources n'ont pas pu être lues
}

## Common actions

action-back = Retour
action-back-to-library = Retour à la bibliothèque
action-cancel = Annuler
action-continue = Continuer
action-create = Créer
action-delete = Supprimer
action-remove = Retirer
action-retry = Réessayer
action-save = Enregistrer
action-see-all = Tout voir
action-switch = Changer
saved = Enregistré

## Home

home-continue = Reprendre
home-recent = Ajoutés récemment
home-installed = Installés
home-recently-played = Joués récemment
home-open-game = Page du jeu
home-last-played = Dernière partie
home-your-playtime = Votre temps de jeu
home-this-month = Ce mois-ci
home-recent-achievements = Derniers succès
home-achievements-empty = Les succès débloqués dans les jeux Steam et RetroAchievements s'affichent ici.
home-community = Nouveau sur le Depot
home-community-empty = Aucun jeu n'est encore arrivé.
home-community-unlinked = Liez un Depot pour voir les jeux qui y arrivent.
home-link-depot = Lier un Depot
home-empty-title = Votre bibliothèque est vide
home-empty-description = Patina trouve les jeux de Steam et de vos dossiers de bibliothèque. Lancez une analyse pour les ajouter.
action-scan-now = Analyser maintenant

## Library

library-list-label = Liste des jeux
library-filter-label = Filtrer les jeux par nom
library-filter-placeholder = Filtrer par nom
library-list-heading = Tous les jeux ({ $count })
library-list-empty = Aucun jeu ne porte ce nom
library-query = Résultats pour « { $query } »
library-title = Bibliothèque
library-filters = Filtres
library-filters-active = Filtres ({ $count })
library-count = { $count ->
    [one] { $count } jeu
   *[other] { $count } jeux
}
game-count = { $count ->
    [one] { $count } jeu
   *[other] { $count } jeux
}
filter-installed-label = Installation
filter-all-games = Tous les jeux
filter-installed = Installés
filter-not-installed = Non installés
filter-store-label = Boutique
filter-all-stores = Toutes les boutiques
filter-platform-label = Plateforme
filter-all-platforms = Toutes les plateformes
sort-label = Trier par
sort-title = Titre
sort-recent = Joués récemment
sort-playtime = Temps de jeu
sort-added = Ajoutés récemment
view-label = Affichage
view-grid = Grille
view-list = Liste
library-filtered-empty = Aucun jeu ne correspond à ces filtres
action-clear-filters = Effacer les filtres
column-title = Titre
column-platform = Plateforme
column-playtime = Temps de jeu
column-last-played = Dernière partie
column-size = Taille

## Game page

action-play = Jouer
action-stop = Arrêter
action-show-folder = Ouvrir le dossier
action-create-shortcut = Créer un raccourci
shortcut-created = Raccourci créé
game-opening = Ouverture
game-running = En cours
game-installed = Installé
game-not-installed = Non installé
game-never-played = Jamais joué
game-missing-title = Ce jeu n'est plus dans votre bibliothèque
game-no-description = Pas encore de description.
game-tags = Genres et étiquettes
game-developer = Développeur
game-publisher = Éditeur
game-released = Sortie
game-size = Taille
game-added = Ajouté
section-about = À propos
section-sources = Sources
section-launch-options = Options de lancement
stat-playtime = Temps de jeu
stat-last-played = Dernière partie
stat-sessions = Sessions
stat-average-session = Session moyenne
stat-first-played = Première partie
source-version = Version { $version }
launch-arguments = Arguments
launch-arguments-help = Séparés par des espaces. Mettez entre guillemets les valeurs qui en contiennent.
launch-environment = Variables d'environnement
launch-environment-help = Une ligne NOM=valeur par variable.
launch-runner = Exécuteur
launch-runner-help = Comment ce jeu Windows tourne sous Linux.
runner-default = Par défaut (Proton le plus récent)
runner-native = Natif
runner-wine = Wine (système)
protondb-tier = ProtonDB : { $tier }
protondb-platinum = Platine
protondb-gold = Or
protondb-silver = Argent
protondb-bronze = Bronze
protondb-borked = Ne fonctionne pas
protondb-pending = En attente

## Downloads

downloads-title = Téléchargements
downloads-empty-title = Aucun téléchargement en cours
downloads-empty-description = Les jeux que vous téléchargez depuis un Depot lié apparaissent ici.

## Settings

settings-title = Paramètres
settings-general = Général
settings-library = Dossiers de bibliothèque
settings-compatibility = Compatibilité
settings-profiles = Profils
settings-about = À propos
setting-language = Langue
language-system = Langue du système
library-no-art-folder = Sans illustration ({ $count })
setting-hide-games-without-art = Ranger les jeux sans illustration dans un dossier
setting-hide-games-without-art-help = Ils quittent la grille de la bibliothèque et attendent dans un dossier Sans illustration à la fin de la liste. La recherche les trouve toujours.
setting-sharp-pictures = Images plus nettes
setting-sharp-pictures-help = Télécharge en arrière-plan des jaquettes, fonds, logos et icônes plus grands, quelques jeux à la fois. Compter jusqu'à 1 Mo de plus par jeu. À désactiver pour économiser l'espace disque et la mémoire.
setting-grid-density = Taille des jaquettes
density-comfortable = Confortable
density-compact = Compacte
setting-start-with-os = Démarrer avec l'ordinateur
setting-start-with-os-help = Patina s'ouvre dans la zone de notification, prêt à lancer vos jeux.
setting-close-to-tray = Rester dans la zone de notification à la fermeture
setting-close-to-tray-help = Le temps de jeu reste suivi et la bibliothèque reste à jour.
setting-auto-scan = Rechercher les nouveaux jeux automatiquement
setting-auto-scan-interval = Analyser toutes les
minutes = { $count } minutes
library-folders-description = Patina cherche les jeux dans ces dossiers, rangés par plateforme, puis par format, puis par jeu.
library-folders-empty = Aucun dossier de bibliothèque pour l'instant
action-add-folder = Ajouter un dossier
folder-free = { $free } libres
folder-unavailable = Non connecté
action-platform-folders = Créer les dossiers de plateformes
platform-folders-title = Créer les dossiers de plateformes
platform-folders-description = Ajoute un dossier par console, puis par format de fichier, pour que chaque jeu ait sa place. Les fichiers déposés dans le dossier d'une console sont reconnus comme les siens. Les dossiers et fichiers existants restent tels quels.
platform-folders-preset-all = Toutes les consoles
platform-folders-preset-nintendo = Nintendo
platform-folders-preset-playstation = PlayStation
platform-folders-preset-xbox = Xbox
platform-folders-preset-sega = Sega
platform-folders-preset-none = Tout décocher
platform-folders-formats = Un dossier par format de fichier
platform-folders-formats-description = Suit la structure que Patina utilise pour ranger vos jeux, par exemple ps2/iso.
action-create-folders = { $count ->
    [one] Créer { $count } dossier
   *[other] Créer { $count } dossiers
}
platform-folders-result = { $created ->
    [one] { $created } dossier créé.
   *[other] { $created } dossiers créés.
} { $existing ->
    [0] {""}
    [one] { $existing } existait déjà.
   *[other] { $existing } existaient déjà.
}
platform-folders-blocked = Un fichier gêne, ces dossiers ont été ignorés : { $paths }
runners-description = Proton et Wine font tourner les jeux Windows sous Linux. Chaque jeu a son propre préfixe.
runners-empty = Aucun Proton ni Wine trouvé
action-install-proton = Installer Proton-GE
proton-downloading = Téléchargement : { $received } sur { $total }
proton-installed = { $name } est installé
profile-active = Actif
action-add-profile = Ajouter un profil
profile-name = Nom
profile-delete-title = Supprimer ce profil ?
profile-delete-body = { $name }, son temps de jeu et son historique sont supprimés. Les jeux restent installés.
about-version-number = Version { $version }
about-licence = Patina est un logiciel libre sous licence GNU GPL 3.0.
about-made-by = Créé par
about-visit-studio = Visiter le studio

## Onboarding

action-get-started = Commencer
onboarding-depot-title = Relier un Depot
onboarding-depot-body = Un Depot est un serveur de jeux tenu par vous ou un ami. Collez le lien envoyé par son propriétaire, ou continuez sans : vous pourrez le relier plus tard dans les paramètres.
onboarding-depot-linked = Relié
onboarding-folder-title = Choisir un dossier de bibliothèque
onboarding-folder-body = Les jeux que vous ajoutez ou téléchargez arrivent ici, rangés par plateforme. Choisissez un disque avec de la place.
onboarding-folder-none = Aucun dossier choisi
onboarding-importing = Importation

# Scènes de la première configuration. onboarding-welcome-to est dessiné avec les minuscules du logo.
onboarding-welcome-to = bienvenue sur
onboarding-welcome-label = Bienvenue sur Patina
onboarding-progress = Étape { $current } sur { $total }
onboarding-gather-scanning = Recherche de vos jeux
onboarding-gather-found = { $count ->
    [one] Un jeu trouvé
   *[other] { $count } jeux trouvés
}
onboarding-gather-stores = { $count ->
    [one] Depuis une boutique de cet ordinateur
   *[other] Depuis { $count } boutiques de cet ordinateur
}
onboarding-gather-none = Aucun jeu trouvé pour l'instant. Vous pourrez ajouter un dossier de bibliothèque dans un instant, ou plus tard dans les paramètres.
onboarding-gather-title = Vos jeux
onboarding-gather-unread = Impossible de lire { $stores }
onboarding-depot-features-left = Vos jeux sur un Depot
onboarding-depot-features-right = Jouer avec vos amis
onboarding-depot-collection-title = Votre collection de jeux
onboarding-depot-collection-body = Installez les jeux que vous hébergez sur chaque PC relié.
onboarding-depot-requests-title = Demandes
onboarding-depot-requests-body = Demandez un jeu : le Depot le trouve et le télécharge.
onboarding-depot-saves-title = Des sauvegardes qui vous suivent
onboarding-depot-saves-body = Vos sauvegardes PC partent sur le Depot après chaque session et reviennent sur vos autres PC.
onboarding-depot-friends-title = Amis et discussion
onboarding-depot-friends-body = Voyez à quoi jouent vos amis, discutez et invitez-les.
onboarding-depot-lan-title = Téléchargements en réseau local
onboarding-depot-lan-body = Installez depuis un PC de votre réseau à pleine vitesse, vérifié par le Depot.
onboarding-drive-label = Disques de cet ordinateur
onboarding-drive-suggested = Suggéré
onboarding-drive-removable = Amovible
onboarding-drive-free = { $free } libres
onboarding-drive-chosen = Les nouveaux jeux iront dans { $path }
onboarding-drive-none = Aucun disque trouvé. Choisissez plutôt un dossier.
onboarding-taste-picked = { $count ->
    [0] Aucun choisi pour l'instant
    [one] Un choisi
   *[other] { $count } choisis
}
onboarding-opening = Ouverture de votre bibliothèque
launch-label = Patina démarre
settings-reduce-motion = Réduire les animations
settings-reduce-motion-help = Désactive les animations, y compris la scène de démarrage et la première configuration. Patina suit aussi le réglage de votre système.
action-choose-folder = Choisir un autre dossier
action-skip-folder = Passer pour l'instant
action-finish-setup = Ouvrir ma bibliothèque

## Errors

error-screen = Cet écran n'a pas pu s'afficher. Rechargez Patina pour réessayer.
action-reload = Recharger
error-title = Un problème est survenu
error-not_found = Cet élément n'existe plus.
error-invalid_input = Certaines valeurs ne sont pas valides. Vérifiez-les et réessayez.
error-already_running = Ce jeu est déjà lancé.
error-restarting = Patina va redémarrer pour une mise à jour. Réessayez quand il sera revenu.
error-not_installed = Installez ce jeu pour y jouer.
error-launch_failed = Le jeu n'a pas pu démarrer. Vérifiez ses options de lancement.
error-runner_missing = Installez Proton ou Wine dans les paramètres pour lancer les jeux Windows.
error-emulator_missing = Configurez d'abord un émulateur pour cette plateforme.
error-network = Patina n'a pas pu accéder au réseau. Vérifiez votre connexion et réessayez.
error-not_linked = Liez d'abord un Depot dans les paramètres.
error-depot_key_refused = Le Depot a refusé cette clé. Elle a peut-être été révoquée : demandez un nouveau lien au propriétaire du Depot.
error-depot_refused = Le Depot a refusé la demande. Réessayez dans quelques minutes, ou demandez à son propriétaire de vérifier le mode d'accès.
error-disk_full = Il n'y a pas assez d'espace libre dans le dossier de bibliothèque.
error-checksum_mismatch = Le téléchargement est endommagé. Réessayez.
error-storage = Patina n'a pas pu lire ou écrire un fichier. Vérifiez le disque et ses droits.
error-internal = Patina a rencontré un problème inattendu. Réessayez, puis redémarrez Patina s'il persiste.

## Stores

store-steam = Steam
store-gog = GOG
store-epic = Epic Games
store-itch = itch.io
store-ea = Application EA
store-ubisoft = Ubisoft Connect
store-battlenet = Battle.net
store-xbox = Xbox
store-amazon = Amazon Games
store-manual = Dossier de bibliothèque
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

## Emulateurs

settings-emulators = Émulateurs
emulators-description = Patina télécharge les émulateurs depuis leurs versions officielles et garde leurs réglages et fichiers à part de toute copie que vous avez installée vous-même.
emulators-empty = Aucun émulateur pour ces plateformes pour l'instant
emulator-label = Émulateur
emulator-name-unavailable = { $name } (pas de téléchargement officiel)
emulator-installed = Version { $version }
emulator-system-copy = Utilise votre copie installée
emulator-unavailable = Pas de téléchargement officiel
emulator-not-installed = Non installé
emulator-downloading = Téléchargement : { $received } sur { $total }
action-install = Installer
action-update = Mettre à jour
action-uninstall = Désinstaller
action-import = Importer
action-replace = Remplacer
action-open-emulator-settings = Ouvrir les réglages des émulateurs
system-files-title = Fichiers système
system-files-help = Extrayez-les de votre propre console, ou récupérez-les depuis votre Depot. Patina ne les télécharge jamais ailleurs.
system-files-own-copy = Votre copie installée garde ses propres clés, firmware et BIOS.
system-file-switch_keys = Clés produit
system-file-switch_firmware = Firmware
system-file-ps2_bios = BIOS
system-file-present = Importé
system-file-missing = Manquant
action-get-from-depot = Récupérer depuis le Depot
emulator-recommended = Recommandé
emulator-recommended-help = Votre Depot a tous les fichiers système dont cet émulateur a besoin.
emulator-name-recommended = { $name } (recommandé)
system-files-depot-error = Impossible de joindre votre Depot pour vérifier ses fichiers système.

## Métadonnées

settings-metadata = Métadonnées
metadata-description = Patina complète les descriptions, genres et illustrations manquants. La boutique Steam et libretro ne demandent aucun compte ; les autres services demandent une clé gratuite, celle de votre Depot lié ou la vôtre, gardée dans le trousseau du système.
setting-fetch-metadata = Récupérer les détails et illustrations
setting-fetch-metadata-help = Chaque jeu est recherché au plus une fois par mois.
metadata-steamgriddb-help = Jaquettes, bannières et logos conçus pour les lanceurs.
metadata-igdb-help = Descriptions, genres et dates de sortie des jeux console. Utilise une application développeur Twitch.
metadata-api-key = Clé d'API
metadata-client-id = Identifiant client
metadata-client-secret = Secret client
metadata-key-saved = Clé enregistrée
metadata-key-none = Aucune clé
action-get-key = Obtenir une clé
action-refresh-metadata = Actualiser toutes les métadonnées
metadata-refreshing = Actualisation en arrière-plan.

## Vérification des ROM

dat-files-title = Vérification des ROM
dat-files-description = Importez des fichiers DAT No-Intro ou Redump. Les ROM et disques dont l'empreinte correspond reçoivent un badge Vérifié.
dat-files-empty = Aucun fichier DAT importé
dat-files-filter = Fichiers DAT
dat-file-details = { $count ->
    [one] { $count } entrée
   *[other] { $count } entrées
}, importé le { $date }
action-import-dat = Importer un fichier DAT

## Page de jeu, jeux émulés

section-dependencies = Prérequis
dependencies-unsupported = Patina ne peut pas encore lancer les jeux de cette plateforme.
game-verified = Vérifié
source-verified = Copie vérifiée : { $name }
launch-emulator = Émulateur
launch-emulator-help = Remplace l'émulateur de la plateforme pour ce jeu.
launch-emulator-default = Par défaut pour la plateforme

error-system_files_missing = Cet émulateur a besoin de clés, d'un firmware ou d'un BIOS. Importez-les dans les réglages.
error-wrong_file = Ce fichier n'est pas celui demandé. Vérifiez-le et choisissez-en un autre.
error-unauthorized = Le service a refusé la clé. Vérifiez-la et enregistrez-la à nouveau.
error-keyring_unavailable = Le trousseau du système est indisponible, les clés ne peuvent pas être enregistrées. Déverrouillez ou installez un service de trousseau et réessayez.

## Réorganisation des ROM

reorganize-title = Ranger les ROM
reorganize-description = Déplacez les ROM et images disque trouvées dans d'autres dossiers vers la structure de la bibliothèque : plateforme, puis format, puis jeu. Vous voyez le plan d'abord, et la dernière modification peut être annulée.
action-organize-roms = Voir le plan
action-undo-reorganize = { $count ->
    [one] Annuler la dernière modification ({ $count } jeu, { $when })
   *[other] Annuler la dernière modification ({ $count } jeux, { $when })
}
reorganize-undone = { $count ->
    [one] { $count } jeu remis en place.
   *[other] { $count } jeux remis en place.
}
reorganize-empty = Toutes les ROM sont déjà rangées
reorganize-mode = Que faire des fichiers
reorganize-mode-move = Les déplacer
reorganize-mode-copy = Les copier et garder les originaux
reorganize-summary = { $count ->
    [one] { $count } jeu sélectionné, { $size }
   *[other] { $count } jeux sélectionnés, { $size }
}
reorganize-item-size = { $count ->
    [one] { $count } fichier, { $size }
   *[other] { $count } fichiers, { $size }
}
reorganize-from = De
reorganize-to = Vers
reorganize-skipped = { $count ->
    [one] { $count } jeu reste à sa place
   *[other] { $count } jeux restent à leur place
}
reorganize-skip-outside_references = sa liste de lecture pointe vers d'autres dossiers
reorganize-skip-target_exists = un fichier du même nom est déjà dans la bibliothèque
action-move-games = { $count ->
    [one] Déplacer { $count } jeu
   *[other] Déplacer { $count } jeux
}
action-copy-games = { $count ->
    [one] Copier { $count } jeu
   *[other] Copier { $count } jeux
}
reorganize-result = { $failed ->
    [0] { $done ->
        [one] { $done } jeu rangé.
       *[other] { $done } jeux rangés.
    }
   *[other] { $done } rangés, { $failed } n'ont pas pu être déplacés et sont restés en place.
}
action-done = Terminé

## Discover
nav-discover = Découvrir
nav-stats = Statistiques
nav-manage-profiles = Gérer les profils
discover-tab-taste = Profil de goûts
discover-spotlight = À la une pour vous
discover-spotlight-picks = Autres choix
discover-view = Voir
discover-free-now = Gratuits à garder
discover-row-recommended = Recommandés pour vous
discover-row-free_now = Gratuits à garder maintenant
discover-row-because_you_played = Parce que vous avez joué à { $subject }
discover-row-new_releases = Nouveautés
discover-row-top_sellers = Meilleures ventes
discover-row-upcoming = Bientôt disponibles
discover-row-top_in_genre = Le meilleur en { $subject }
discover-row-on_sale = En promotion
discover-row-something_different = Quelque chose de différent
discover-empty-title = Découvrir se prépare
discover-empty-description = Patina lit les pages d'accueil des boutiques en arrière-plan. Il faut une connexion à internet, et la première fois prend une minute.
discover-limited-title = Aucun jeu de la boutique ne convient à ce profil
discover-limited-description = Les jeux de la boutique s'affichent ici dès qu'ils ont une classification d'âge dans la limite de ce profil.
discover-filtered-empty = Aucun jeu ne correspond à ces filtres
discover-taste-prompt-title = Obtenez des recommandations
discover-taste-prompt-body = Choisissez quelques jeux que vous aimez, ou jouez un peu, et Patina classera les jeux pour vous.
discover-owned = Dans votre bibliothèque
discover-free = Gratuit
discover-free-until = Gratuit jusqu'au { $date }
discover-coming-soon = Bientôt disponible
discover-wishlisted = Dans votre liste de souhaits
points-percent = { $percent } %
points-summary = Score de { $total } sur 100 : { $parts }
points-reviews = avis +{ $points }
points-fame = notoriété +{ $points }
points-players = joueurs en ce moment +{ $points }
points-taste = vos goûts +{ $points }
points-wishlist = dans la liste de souhaits +{ $points }
points-deal = en promotion +{ $points }
points-ai = contenu généré par IA -{ $points }
points-ai-badge = Contenu IA
reviews-none = Pas encore d'avis
reviews-few = { $count ->
    [one] Un avis
   *[other] { $formatted } avis
}
discover-show-more = Plus ({ $count })
discover-show-less = Afficher moins
hover-released = Sorti le { $date }
hover-coming = Sortie prévue { $date }
hover-reviews = Toutes les évaluations
spotlight-screenshots = Captures d'écran
spotlight-screenshot = Capture { $number }
reviews-short = { $percent } ({ $count })
reviews-band = { $band } ({ $formatted })
reviews-overwhelmingly-positive = Extrêmement positives
reviews-very-positive = Très positives
reviews-positive-band = Positives
reviews-mostly-positive = Plutôt positives
reviews-mixed = Moyennes
reviews-mostly-negative = Plutôt négatives
reviews-negative = Négatives
reviews-very-negative = Très négatives
reviews-overwhelmingly-negative = Extrêmement négatives
match-percent = { $percent } % de correspondance
match-played = Vous avez joué { $hours } h à { $title }
match-likes = aime { $reasons }
feedback-label = Notez ce jeu
action-thumbs-up = Plus de jeux comme celui-ci
action-thumbs-down = Moins de jeux comme celui-ci
action-not-interested = Pas intéressé
action-pick-favourites = Choisir des favoris
action-refresh = Actualiser
action-skip = Passer
action-close = Fermer
action-edit = Modifier
action-like = Aimer
action-mute = Ne jamais afficher
action-reset = Réinitialiser

## Store game page
store-game-missing = Ce jeu de la boutique n'est plus dans Découvrir.
action-back-to-discover = Retour à Découvrir
action-open-in-library = Ouvrir dans la bibliothèque
action-view-on-store = Voir sur la boutique
action-add-to-wishlist = Ajouter à la liste de souhaits
action-wishlisted = Dans la liste de souhaits
store-price = Prix
store-releases = Sortie
store-score = Note Metacritic
store-reviews = Avis sur la boutique
store-age-rating = Classification
store-age = { $age } ans et plus

## Wishlist and calendar
wishlist-empty-title = Votre liste de souhaits est vide
wishlist-empty-description = Ajoutez des jeux depuis leur page dans Découvrir pour suivre leur prix et leur date de sortie.
calendar-empty-title = Rien au calendrier
calendar-empty-description = Les dates de sortie des jeux à venir et de votre liste de souhaits, et la fin des jeux offerts, s'affichent ici.
calendar-release = Sortie
calendar-wishlisted-release = Sortie d'un souhait
calendar-free-until = Fin de l'offre gratuite

## Taste profile
taste-favourites = Favoris
taste-favourites-description = Les jeux que vous aimez comptent beaucoup dans vos recommandations.
taste-favourites-empty = Aucun favori pour l'instant
taste-learned = Ce que Patina pense que vous aimez
taste-learned-description = Appris du temps de jeu, des parties récentes, de la progression, des avis et des favoris. Aimez ou masquez un élément pour corriger.
taste-empty-title = Rien d'appris pour l'instant
taste-empty-description = Jouez à quelques jeux ou choisissez des favoris, et vos goûts s'afficheront ici.
taste-kind-genre = Genres
taste-kind-tag = Étiquettes
taste-kind-platform = Plateformes
taste-kind-era = Décennies
favourites-help = Sélectionnez les jeux que vous aimez. Chaque choix est enregistré aussitôt.
favourites-none-title = Aucun jeu à choisir pour l'instant
favourites-none-description = Importez votre bibliothèque ou attendez que Découvrir lise la boutique, puis réessayez.
onboarding-taste-title = Choisissez quelques jeux que vous aimez
onboarding-taste-body = Ils servent de base à vos recommandations dans Découvrir. Vous pourrez les changer plus tard dans votre profil de goûts.

## Completion and stats
completion-label = Progression
completion-none = Aucun statut
completion-backlog = À jouer
completion-playing = En cours
completion-beaten = Terminé
completion-abandoned = Abandonné
game-history = Temps de jeu par mois
game-history-empty = Les sessions lancées depuis Patina s'affichent ici, par mois.
chart-show-table = Afficher le tableau
chart-show-chart = Afficher le graphique
chart-month = Mois
days = { $count ->
    [one] { $count } jour
   *[other] { $count } jours
}
stats-title = Vos statistiques
stats-total-playtime = Temps de jeu total
stats-games-played = Jeux lancés
stats-of-total = { $count } sur { $total }
stats-current-streak = Série en cours
stats-longest-streak = Plus longue série
stats-history = Joué depuis Patina
stats-history-empty = Les sessions lancées depuis Patina s'affichent ici, par mois.
stats-top-games = Les plus joués
stats-platforms = Plateformes
stats-genres = Genres
stats-none-played = Rien de joué pour l'instant.
stats-no-genres = Aucun genre connu pour l'instant. Ils arrivent avec les métadonnées des jeux.
stats-completion = Progression
stats-completion-help = Choisissez un statut sur la page d'un jeu
stats-empty-title = Pas encore de statistiques
stats-empty-description = Importez votre bibliothèque, puis jouez à un jeu pour voir vos statistiques ici.

## Profiles with limits
setting-hide-adult = Masquer les jeux pour adultes
setting-hide-adult-help = Masque les jeux pour adultes et érotiques dans la bibliothèque, la recherche et Découvrir. Les profils enfants les masquent toujours.
profiles-locked = Un profil enfant est actif : les profils et les limites ne peuvent pas changer. Passez à un autre profil pour les gérer.
profile-child = Profil enfant
profile-child-help = Un profil enfant ne peut pas changer les profils, les limites ni le filtre de contenu, et masque les jeux de la boutique sans classification.
profile-child-active-help = Passez à un autre profil avant de faire de celui-ci un profil enfant.
profile-age-limit = Limite d'âge
profile-age-limit-help = Masque les jeux classés au-dessus de cet âge (PEGI, USK ou ESRB).
profile-no-age-limit = Aucune limite
profile-age-limit-badge = PEGI { $age }
profile-has-pin = Code
profile-edit-title = Modifier { $name }
profile-set-pin = Définir un code
profile-change-pin = Changer le code
profile-pin-help = Demandé quand quelqu'un sur un profil enfant passe à ce profil. 4 à 8 chiffres.
profile-pin-length = Un code a 4 à 8 chiffres.
profile-remove-pin = Supprimer le code
pin-title = Saisissez le code de { $name }
pin-label = Code
error-profile_locked = Un profil enfant ne peut pas changer les profils ni les limites.
error-wrong_pin = Ce code n'est pas le bon. Réessayez.
error-too_many_attempts = Trop de codes erronés. Attendez 30 secondes et réessayez.

## Depot et téléchargements
settings-depot = Depot
downloads-empty-linked = Installez un jeu depuis { $depot } et il apparaîtra ici.
downloads-schedule-link = Horaires et limite de débit
downloads-bar-label = { $title }, ouvrir les téléchargements
downloads-bar-queued = { $count ->
    [one] Un téléchargement en attente
   *[other] { $count } téléchargements en attente
}
downloads-bar-percent = { $percent } %
downloads-bar-more = +{ $count } autres
task-phase-downloading = Téléchargement
task-phase-installing = Installation
task-phase-completed = Installé
task-phase-failed = L'installation a échoué. Ouvrez les paramètres pour réessayer.
downloads-current = Téléchargement en cours
downloads-queue = À suivre ({ $count })
downloads-failed = Échecs
downloads-completed = Terminés
action-clear-finished = Effacer les terminés
action-browse-depot = Parcourir les jeux du Depot
action-link-depot = Lier le Depot
action-unlink-depot = Délier le Depot
action-sync-depot = Synchroniser
action-pause = Mettre en pause
action-resume = Reprendre
action-move-up = Monter
action-move-down = Descendre
action-cancel-download = Annuler le téléchargement
action-remove-download = Retirer de la liste
download-downloading = Téléchargement
download-verifying = Vérification des fichiers
download-installing = Installation
download-queued = En attente
download-paused = En pause
download-update-of = { $platform }, mise à jour
download-scheduled = En attente de la plage horaire
download-failed = Le téléchargement a échoué.
download-installed = Installé
download-status = État
download-speed-label = Débit
download-speed = { $speed }/s
download-time-left = Temps restant
download-under-a-minute = Moins d'une minute
download-size = Téléchargé
download-of = { $done } sur { $total }
download-none = Aucun
download-progress-label = Progression du téléchargement de { $title }
download-graph-label = Débit de téléchargement sur la dernière minute, pic à { $peak }
game-downloading = Téléchargement
game-updating = Mise à jour en cours
game-update-versions = Version { $from } vers { $to }
game-update-new-build = Nouvelle version
game-update-size = { $size } à télécharger
depot-link-heading = Depot lié
depot-link-help = Collez le lien envoyé par le propriétaire du Depot. Il contient l'adresse du Depot et votre clé ; la clé est gardée dans le trousseau du système.
depot-link-label = Lien du Depot
depot-child-not-allowed = Un profil enfant ne peut pas lier de Depot. Demandez à un parent de le lier depuis son profil.
depot-signed-in-as = Connecté en tant que { $name }
depot-pinned = Certificat épinglé
depot-never-synced = Pas encore synchronisé.
depot-synced = Synchronisé { $when }.
depot-sync-done = { $count ->
    [one] 1 jeu sur le Depot.
   *[other] { $count } jeux sur le Depot.
}
depot-unlink-title = Délier ce Depot ?
depot-unlink-description = Ses jeux non installés quittent la bibliothèque, et la clé est supprimée de cet ordinateur. Les jeux installés restent et se lancent toujours.
depot-confirm-title = Lier ce Depot ?
depot-confirm-description = Un lien demande à Patina de se connecter à ce Depot. Liez-le seulement si vous faites confiance à la personne qui l'a envoyé.
depot-confirm-replaces = Ce lien remplace celui vers { $depot }.
depot-confirm-pinned = Patina n'acceptera que le certificat propre à ce Depot.
depot-confirm-public-certificate = Ce Depot utilise un certificat public, vérifié comme pour un site web.
download-schedule-heading = Téléchargements en arrière-plan
download-schedule-help = Les mises à jour et les téléchargements planifiés ne se font que dans cette plage. Ceux que vous lancez vous-même commencent tout de suite.
download-window-start = De
download-window-end = Jusqu'à
download-window-any-time = La même heure de début et de fin veut dire à toute heure.
setting-predownload-updates = Télécharger les mises à jour en arrière-plan
setting-predownload-updates-help = Les nouvelles versions des jeux installés depuis le Depot se téléchargent pendant la plage ci-dessus et remplacent l'ancienne. Vos sauvegardes restent.
setting-pause-while-playing = Mettre en pause pendant une partie
setting-pause-while-playing-help = Les téléchargements en arrière-plan attendent la fin de votre partie.
download-speed-limit = Limite de débit
download-speed-limit-help = S'applique à tous les téléchargements.
download-no-limit = Aucune limite

## Configuration du jeu
setup-title = À configurer avant de jouer
setup-from-depot = Le propriétaire du Depot a listé ce dont ce jeu a besoin. Patina lance ces étapes une fois, avant le premier lancement.
setup-detected = Patina a trouvé des installeurs dont ce jeu peut avoir besoin. Lancez ceux que vous voulez, puis jouez.
setup-winetricks = Composants Windows
setup-manual-done = Fait
setup-linux-only = Linux seulement
setup-step-done = Fait
setup-report = Envoyer ces étapes au propriétaire du Depot
setup-report-help = Le propriétaire peut faire des étapes réalisées la configuration de ce jeu pour tous les joueurs.
action-run-step = Lancer
action-setup-and-play = Configurer et jouer
action-skip-setup = Passer la configuration
action-finish-and-play = Jouer

## Requests
nav-requests = Demandes
requests-title = Demandes
requests-help = Les jeux et fichiers système demandés au propriétaire du Depot. Vous les retrouvez ici une fois prêts.
requests-no-depot = Liez un Depot pour demander des jeux
requests-no-depot-help = Les demandes vont au propriétaire du Depot auquel votre launcher est lié.
action-open-depot-settings = Ouvrir les paramètres du Depot
requests-empty = Aucune demande pour l'instant
requests-empty-help = Quand le Depot n'a pas un jeu, demandez-le à son propriétaire depuis la page du jeu dans Découvrir.
action-browse-discover = Parcourir Découvrir
requests-open = { $count ->
    [one] En cours, 1 demande
   *[other] En cours, { $count } demandes
}
requests-closed = Terminées
request-system-file-title = { $file } pour { $platform }
request-asked-on = Demandé le { $date }
request-following = Suivie
request-others = { $count ->
    [one] 1 autre personne l'a demandé
   *[other] { $count } autres personnes l'ont demandé
}
action-withdraw = Retirer
request-declined = Le propriétaire a refusé cette demande.
request-declined-because = Le propriétaire a refusé cette demande : { $reason }
request-timeline = Avancement de la demande
request-status-requested = Demandé
request-status-approved = Accepté
request-status-searching = Recherche
request-status-found = Trouvé
request-status-downloading = Téléchargement
request-status-importing = Import
request-status-ready = Prêt
request-status-declined = Refusé
request-status-cancelled = Retiré
action-request-game = Demander le jeu
action-notify-me = Me prévenir
action-request-from-depot = Demander au Depot
system-file-requested = Demandé
action-open-game = Ouvrir le jeu

notifications-title = Notifications
notifications-button = Notifications
notifications-button-unread = Notifications, { $count } non lues
notifications-unread = Non lue
notifications-empty = Rien de nouveau. Le suivi des demandes, les nouvelles versions et les alertes du Depot s'affichent ici.
action-clear-notifications = Tout effacer
notification-request-requested = Vous avez demandé { $title }.
notification-request-approved = Le propriétaire du Depot a accepté votre demande pour { $title }.
notification-request-searching = Le Depot cherche { $title }.
notification-request-found = Le Depot a trouvé { $title }.
notification-request-downloading = Le Depot télécharge { $title }.
notification-request-importing = Le Depot ajoute { $title } à sa bibliothèque.
notification-request-ready = { $title } est prêt à installer.
notification-request-declined = Le propriétaire du Depot a refusé votre demande pour { $title }.
notification-request-cancelled = Votre demande pour { $title } a été retirée.
notification-update = Une nouvelle version de { $title } est prête à télécharger.
notification-update-version = { $title } { $version } est prêt à télécharger.
notification-alert-disk_low = Le disque du Depot est presque plein.
notification-alert-storage_unavailable = Un dossier de stockage du Depot est inaccessible.
notification-alert-scan_failed = Le Depot n'a pas pu analyser sa bibliothèque.
notification-alert-backup_failed = La sauvegarde du Depot a échoué.
notification-alert-import_failed = Une importation du Depot a échoué.
settings-notifications = Notifications
settings-notifications-hint = La cloche garde toutes les notifications. Ces réglages choisissent celles qui s'affichent aussi sur le bureau quand Patina est en arrière-plan.
settings-notify-requests = Suivi des demandes
settings-notify-requests-hint = Quand le propriétaire du Depot accepte, refuse ou livre ce que vous avez demandé.
settings-notify-updates = Mises à jour des jeux
settings-notify-updates-hint = Quand le Depot a une nouvelle version d'un jeu installé.
settings-notify-alerts = Alertes du Depot
settings-notify-alerts-hint = Quand le propriétaire du Depot vous a choisi pour être prévenu de l'espace disque, du stockage, des analyses et des sauvegardes.
notification-alert-search_unavailable = Une source de recherche du Depot ne répond pas.
notification-alert-downloader_unavailable = Le Depot ne joint pas son client de téléchargement.

action-install-with-steam = Installer avec Steam
action-install-with-gog = Installer avec Heroic
action-install-with-epic = Installer avec Heroic
action-install-with-itch = Installer avec itch
action-install-with-amazon = Installer avec Heroic
game-owned-not-installed = Possédé, non installé
game-install-opened = Terminez l'installation là-bas ; le jeu apparaît au prochain scan.

# Sauvegardes
section-saves = Sauvegardes
action-back-up-saves = Sauvegarder maintenant
action-restore = Restaurer
saves-unsupported = Emplacement des sauvegardes inconnu
saves-unsupported-hint = Patina trouve les sauvegardes grâce au manifeste Ludusavi, qui ne liste pas encore ce jeu.
saves-files-here = { $count ->
    [one] Un fichier de sauvegarde sur cet ordinateur.
   *[other] { $count } fichiers de sauvegarde sur cet ordinateur.
}
saves-backed-up = Sauvegardes copiées.
saves-nothing-to-back-up = Aucun fichier de sauvegarde pour l'instant. Jouez d'abord au jeu.
saves-depot-unreachable = Le Depot n'a pas répondu : seules les copies sur cet ordinateur sont affichées.
saves-empty = Aucune copie pour l'instant. Patina copie les sauvegardes après chaque session.
saves-entry-detail = { $count ->
    [one] Un fichier
   *[other] { $count } fichiers
}, { $size }, { $playtime } de jeu
saves-on-this-computer = Sur cet ordinateur
saves-on-depot = Sur le Depot
saves-reason-session = Après une partie
saves-reason-manual = Copie manuelle
saves-reason-before_restore = Avant une restauration
saves-reason-from_depot = Depuis le Depot
saves-restore-title = Restaurer les sauvegardes
saves-restore-body = Remplacer les sauvegardes de ce jeu par la copie du { $date } faite sur { $device } ? Les sauvegardes actuelles sont copiées avant, vous pourrez revenir en arrière.
saves-restored = { $count ->
    [one] Un fichier restauré.
   *[other] { $count } fichiers restaurés.
}
setting-back-up-saves = Copier les sauvegardes PC
setting-back-up-saves-help = Après chaque session, garder une copie des sauvegardes du jeu. Les 10 plus récentes restent sur cet ordinateur.
settings-sync-saves = Synchroniser les sauvegardes avec le Depot
settings-sync-saves-hint = Envoyer les copies au Depot et, avant de jouer, restaurer les sauvegardes plus récentes faites sur un autre ordinateur.
saves-unsupported-emulator-hint = Patina copie les sauvegardes des jeux console lancés dans l'Eden, le Citron ou le PCSX2 installé par Patina, une fois l'identifiant ou le numéro de série du jeu connu.

# Succès
section-achievements = Succès
achievements-milestones = Étapes Patina
milestone-first_launch = Premier lancement
milestone-one_hour = Une heure de jeu
milestone-ten_hours = Dix heures de jeu
milestone-beaten = Terminé
milestone-reached = Atteint
milestone-not-yet = Pas encore
achievements-need-steam-key = Les succès Steam demandent une clé Steam, sur votre Depot ou la vôtre.
action-open-metadata-settings = Ouvrir les réglages des métadonnées
achievements-stale = Steam n'a pas répondu : cette liste n'est peut-être pas à jour.
achievements-steam-count = Succès Steam : { $unlocked } sur { $total }
achievements-progress = Succès débloqués
achievements-self-reported-hint = Cette copie ne vient pas de Steam : cochez les succès obtenus. Ils sont marqués déclarés et ne comptent pas dans les classements.
achievements-hidden = Succès caché
achievements-unlocked-on = Débloqué le { $date }
achievements-percent = { $percent } % des joueurs
achievements-self-reported = Déclaré
achievements-earned = Obtenu
metadata-steam-help = Votre propre clé d'API Web Steam, pour les listes de succès et les jeux Steam que vous possédez sans les avoir installés. Les détails de jeu de votre profil Steam doivent être publics pour que Steam les partage.
achievements-need-retro-key = RetroAchievements demande votre nom d'utilisateur, et une clé sur votre Depot ou la vôtre.
achievements-retro-count = RetroAchievements : { $unlocked } sur { $total }, { $points } points
achievements-points = { $points } points
achievements-hardcore = Hardcore
metadata-retroachievements-help = Votre clé d'API Web, pour la progression des succès des jeux NES, SNES, Game Boy, Game Boy Color, Game Boy Advance et Nintendo 64.
metadata-username = Nom d'utilisateur

# Téléchargements en réseau local
settings-lan = Réseau local
settings-lan-hint = Les téléchargements du Depot viennent des launchers de votre réseau qui ont déjà le jeu, quand il y en a. Chaque fichier est vérifié auprès du Depot.
settings-lan-sharing = Partager mes jeux du Depot sur le réseau local
settings-lan-sharing-hint = Les autres launchers peuvent télécharger les jeux du Depot installés ici. Le partage s'interrompt pendant que vous jouez.
settings-lan-scope = Qui peut télécharger depuis cet ordinateur
settings-lan-scope-own_devices = Seulement mes appareils
settings-lan-scope-depot_people = Toute personne autorisée par le Depot

# Big Picture
big-picture-open = Ouvrir Big Picture
big-picture-leave = Quitter Big Picture
big-picture-leave-hint = Quitter Big Picture (F11)
big-picture-card-pill = Sur une carte sélectionnée, afficher
big-picture-card-playtime = Temps de jeu
big-picture-card-age = Classification par âge
big-picture-card-players = Coopération ou solo
card-age = { $age }+
card-coop = Coop
card-solo = Solo
big-picture-hint-select = Choisir
big-picture-hint-back = Retour
big-picture-hint-search = Rechercher
big-picture-hint-power = Alimentation
big-picture-hint-play = Jouer
big-picture-details = Détails
big-picture-row-depot = Nouveau sur votre Depot
glyph-cross = Croix
glyph-circle = Rond
glyph-square = Carré
glyph-triangle = Triangle
glyph-menu = Menu
glyph-view = Affichage
osk-label = Clavier à l'écran
osk-backspace = Effacer
osk-space = Espace
osk-done = Terminé
osk-enter = Valider
osk-shift = Majuscule
osk-symbols = Symboles
osk-letters = Lettres
osk-accents = Accents
osk-suggestions = Suggestions
power-title = Alimentation
power-exit = Quitter Big Picture
power-switch_to_desktop = Passer au bureau
power-sleep = Mettre en veille
power-restart = Redémarrer
power-shut_down = Éteindre
power-confirm-restart = Redémarrer l'ordinateur maintenant ? Le travail non enregistré dans les autres applications sera perdu.
power-confirm-shut_down = Éteindre l'ordinateur maintenant ? Le travail non enregistré dans les autres applications sera perdu.
settings-big-picture = Big Picture
big-picture-start = Ouverture de Big Picture
big-picture-home-button = Ouvrir avec le bouton Home de la manette
big-picture-home-button-hint = Fonctionne partout tant qu'aucun jeu n'est lancé. Windows réserve ce bouton à la Xbox Game Bar : utilisez plutôt la combinaison ci-dessous.
big-picture-combo = Ouvrir en maintenant la combinaison pour quitter
big-picture-combo-hint = Quand le bouton Home est déjà pris. C'est Select et Start, sauf changement dans Émulateurs. Pendant un jeu émulé, elle quitte le jeu.
big-picture-at-login = Démarrer en Big Picture avec l'ordinateur
big-picture-at-login-hint = Pour un PC de salon ou une console portable. Nécessite Démarrer avec l'ordinateur dans Général.
big-picture-new-display = Basculer quand une télé devient l'écran principal
big-picture-new-display-hint = Et revenir au bureau quand elle est débranchée.
big-picture-after-sleep = Revenir en Big Picture après la veille
big-picture-look = Apparence et son
big-picture-distance = Distance de l'écran
big-picture-distance-hint = Plus loin agrandit le texte et les jaquettes.
big-picture-distance-near = Proche, comme une console portable
big-picture-distance-normal = Normale
big-picture-distance-far = Loin, comme une télé de salon
big-picture-motion = Fonds animés
big-picture-motion-hint = Un lent mouvement de l'image du jeu sélectionné, ou de sa lumière sous Linux, en pause après une minute sans action. Désactivé quand le système demande moins d'animations.
big-picture-sounds = Sons des menus
big-picture-rumble = Vibrations
big-picture-rumble-hint = Une légère vibration aux déplacements et aux choix, si la manette et le système le permettent.
big-picture-level-0 = Désactivé
big-picture-level-20 = Faible
big-picture-level-40 = Moyen
big-picture-level-70 = Fort
big-picture-level-100 = Maximum
big-picture-session = Session Patina
big-picture-session-hint = Ajoute Patina à l'écran de connexion comme une session à part : Patina en plein écran dans gamescope, comme une console. Passer au bureau, dans le menu d'alimentation, revient au bureau depuis lequel vous l'installez.
big-picture-session-no-gamescope = Installez d'abord gamescope, par exemple avec pacman -S gamescope.
big-picture-session-installed = Installée
big-picture-session-other = Installée pour une autre copie de Patina
big-picture-session-install = Installer la session
big-picture-session-remove = Retirer la session
big-picture-menu = Menu des applications
big-picture-menu-hint = Une AppImage n'ajoute rien au menu des applications. Ajoutez-y Patina et Patina Big Picture.
big-picture-menu-hint-deck = Ajoutez Patina et Patina Big Picture au menu des applications, puis dans Steam choisissez Ajouter un jeu non-Steam et prenez Patina Big Picture pour jouer depuis le mode Jeu.
big-picture-menu-add = Ajouter au menu des applications
big-picture-menu-update = Mettre à jour le menu des applications

# Amis et confidentialité
nav-friends = Amis
friends-title = Amis
friends-empty-title = Pas encore d'amis
friends-empty-description = Ajoutez des personnes depuis la page Fil, où tout le monde sur le Depot est affiché.
friends-incoming = Vous ont demandé
friends-you = Votre statut
friends-status = Message de statut
friends-status-placeholder = Que faites-vous ?
friends-add = Ajouter en ami
friends-cancel = Annuler la demande
friends-accept = Accepter
friends-decline = Refuser
friends-remove = Retirer des amis
presence-offline = Hors ligne
presence-online = En ligne
presence-away = Absent
presence-playing = Joue à { $title }
person-missing = Cette personne n'est pas sur le Depot
person-member-since = Sur le Depot depuis le { $date }
person-stats = Statistiques
person-total-playtime = Temps de jeu
person-games-played = Jeux joués
person-no-recent = Aucun jeu joué pour l'instant.
person-stats-hidden = Non partagé avec vous.
notification-friend-request = { $name } vous a envoyé une demande d'ami.
settings-notify-friends = Demandes d'ami
settings-notify-friends-hint = Quand quelqu'un sur le Depot demande à être votre ami.
settings-privacy = Confidentialité
privacy-pause-tracking = Suspendre le suivi
privacy-pause-tracking-hint = Jouer sans enregistrer le temps de jeu ni dire au Depot à quoi vous jouez. Un badge dans la barre du haut le rappelle tant que c'est actif.
privacy-tracking-paused = Suivi suspendu
privacy-needs-depot = Liez un Depot pour choisir qui voit votre profil, vos statistiques et votre activité.
privacy-depot = Sur le Depot
privacy-depot-hint = Le Depot les applique à tout ce qu'il envoie : les sections masquées n'arrivent jamais aux autres launchers.
privacy-visibility-community = Tout le Depot
privacy-visibility-friends = Amis
privacy-visibility-me = Moi seulement
privacy-section-profile = Profil
privacy-section-profile-hint = Votre message de statut et votre bio.
privacy-section-stats = Statistiques
privacy-section-stats-hint = Temps de jeu et jeux récents.
privacy-section-activity = Activité
privacy-section-activity-hint = Si vous êtes en ligne et à quoi vous jouez.
privacy-section-played_together = Joué ensemble
privacy-section-played_together-hint = Les amis avec qui vous jouez et vos jeux en commun.
privacy-invisible = Apparaître hors ligne
privacy-invisible-hint = Personne ne vous voit en ligne ni en jeu.
privacy-hidden-games = { $count ->
    [0] Aucun jeu masqué. Masquez un jeu depuis sa page.
    [one] 1 jeu masqué. Les jeux masqués n'apparaissent jamais dans votre présence, votre activité ni vos statistiques.
   *[other] { $count } jeux masqués. Les jeux masqués n'apparaissent jamais dans votre présence, votre activité ni vos statistiques.
}
section-privacy = Confidentialité
game-hide-from-friends = Masquer à mes amis
game-hide-from-friends-hint = Ne jamais montrer ce jeu dans votre présence, votre activité ni vos statistiques sur le Depot.

# Fil d'activité et avis
feed-new-game = { $title } est arrivé sur le Depot
feed-no-comments = Pas encore de commentaires.
feed-comment = Commentaire
feed-comment-placeholder = Écrire un commentaire
feed-send = Envoyer
feed-delete-comment = Supprimer le commentaire
feed-empty-title = Pas encore de jeux
feed-empty-description = Les jeux s'affichent ici à leur arrivée sur le Depot.
feed-load-more = Charger la suite
section-reviews = Avis
review-positive = Recommandé
review-negative = Non recommandé
review-ask = Le recommanderiez-vous ?
review-yours = Votre avis
review-recommend = Recommander
review-not-recommend = Pas pour moi
review-text = Avis
review-placeholder = Dites pourquoi, si vous voulez
review-save = Enregistrer l'avis
review-delete = Supprimer l'avis
review-none = Aucun avis sur ce Depot pour l'instant.
review-summary = { $positive } le recommandent, { $negative } non

# Discussion
nav-chat = Discussion
nav-unread = { $count ->
    [one] 1 non lu
   *[other] { $count } non lus
}
friends-message = Écrire
chat-title = Discussion
chat-conversations = Conversations
chat-no-friends = Ajoutez des amis pour leur écrire.
chat-pick = Choisissez une conversation
chat-pick-description = Vos amis sur le Depot sont à gauche. Les messages restent sur le Depot ; son propriétaire ne lit que les messages signalés.
chat-missing = Cette personne n'est pas sur le Depot
chat-say-hello = Aucun message pour l'instant
chat-deleted = Message supprimé
chat-delete = Supprimer le message
chat-report = Signaler au propriétaire du Depot
chat-reported = Signalé
chat-block = Bloquer
chat-unblock = Débloquer
chat-older = Voir les messages plus anciens
chat-empty = Dites bonjour à { $name }.
chat-messages = Messages
chat-you-blocked = Vous avez bloqué cette personne. Débloquez-la pour lui écrire.
chat-cannot-send = Vous ne pouvez écrire qu'à vos amis, et pas à quelqu'un qui vous a bloqué.
chat-message = Message
chat-placeholder = Écrire un message
chat-link-game = Jeu
chat-enter-hint = Entrée envoie, Maj+Entrée ajoute une ligne
chat-key-disabled = Le propriétaire du Depot a désactivé la discussion pour cet appareil.
chat-muted = Le propriétaire du Depot a coupé votre discussion jusqu'au { $date }.
notification-chat-message = { $name } vous a envoyé un message.
settings-notify-chat = Messages
settings-notify-chat-hint = Quand un ami vous écrit, une fois jusqu'à ce que vous lisiez.

# Jouer ensemble
section-play-together = Jouer avec des amis
together-netplay-hint = Hébergez une partie en réseau dans RetroArch et invitez des amis. Ils se connectent à cet ordinateur sur votre réseau ou par un VPN comme Tailscale ; Patina ne relaie pas le jeu.
together-invite-hint = Invitez des amis à jouer. Ils lancent le jeu de leur côté et vous retrouvent dans son propre multijoueur.
together-host = Héberger en réseau
together-invite = Inviter des amis
together-host-title = Héberger { $title }
together-invite-title = Inviter des amis à { $title }
together-host-start = Héberger et inviter
together-invite-send = Envoyer les invitations
together-address = Adresse où vos amis se connectent
together-address-hint = L'adresse de cet ordinateur vers le Depot. Changez-la si vos amis vous joignent autrement.
together-port = Port
together-friends = Amis à inviter
together-no-friends = Ajoutez des amis sur la page Amis pour les inviter.
invite-netplay = { $name } vous invite à jouer en réseau à { $title }
invite-plain = { $name } vous invite à jouer à { $title }
invite-not-in-library = Ce jeu n'est pas dans votre bibliothèque.
invite-join = Rejoindre
invite-play = Jouer
invite-decline = Refuser
notification-invite = { $name } vous invite à jouer à { $title }.
privacy-discord = Afficher mon jeu sur Discord
privacy-discord-hint = Discord affiche le jeu et depuis combien de temps vous jouez, quand l'application Discord est ouverte. Le mode invisible, la pause du suivi et les jeux masqués sur le Depot restent hors de Discord.

# Connexion Discord
discord-sign-in-heading = Se connecter avec Discord
discord-sign-in-help = Si le propriétaire du Depot a configuré Discord, connectez-vous avec votre compte Discord au lieu d'un lien. Patina ouvre la connexion dans votre navigateur et revient ici.
discord-sign-in-address = Adresse du Depot
discord-sign-in-waiting = Terminez la connexion dans votre navigateur.
action-sign-in-discord = Se connecter avec Discord
discord-login-signed_in-title = Depot lié
discord-login-signed_in = Discord a confirmé votre identité, et cet appareil a maintenant sa propre clé.
discord-login-pending-title = En attente du propriétaire
discord-login-pending = Le propriétaire du Depot n'a pas encore accepté votre compte Discord. Une demande lui a été envoyée ; reconnectez-vous une fois qu'elle est acceptée.
discord-login-refused-title = Connexion refusée
discord-login-refused = Votre compte est désactivé sur ce Depot. Demandez à son propriétaire.
discord-login-cancelled-title = Connexion annulée
discord-login-cancelled = Discord n'a pas confirmé la connexion. Réessayez quand vous le souhaitez.
discord-login-expired-title = Connexion expirée
discord-login-expired = La connexion a pris trop de temps ou a déjà servi. Recommencez depuis Patina.
discord-login-failed-title = Échec de la connexion
discord-login-failed = Discord ou le Depot n'a pas répondu comme prévu. Réessayez dans un moment.
downloads-quota-day = { $used } sur { $total } téléchargés depuis le Depot ces dernières 24 heures.
downloads-quota-month = { $used } sur { $total } téléchargés depuis le Depot ces 30 derniers jours.
downloads-quota-used-up = Les nouveaux téléchargements attendent que les plus anciens sortent de cette période.
error-quota_reached = Cet appareil a atteint sa limite de téléchargement du Depot. Les téléchargements reprennent quand les plus anciens sortent de la période, ou demandez au propriétaire du Depot.
error-sharing_allowance_reached = Vous avez utilisé votre espace pour les données d'émulateur partagées sur le Depot. Retirez l'un de vos caches partagés, ou demandez au propriétaire du Depot.
error-depot_storage_full = Le disque du Depot est presque plein. Demandez au propriétaire du Depot de libérer de l'espace.

# Mises à jour de Patina
app-updates-heading = Mises à jour de Patina
app-updates-channel = Canal
app-updates-channel-hint = La bêta reçoit les nouveautés plus tôt, avec plus de bugs. Chaque mise à jour est vérifiée avec la signature de Patina avant d'être installée.
app-updates-channel-stable = Stable
app-updates-channel-beta = Bêta
app-updates-automatic = Rechercher les mises à jour au démarrage et une fois par jour
app-updates-current = Patina est à jour.
app-updates-available = Patina { $version } est disponible. Vous avez la { $current }.
app-updates-failed-before = Cette version n'a pas bien démarré sur ce PC. Vous pouvez l'essayer à nouveau.
app-updates-packaged = Un gestionnaire de paquets a installé Patina sur ce PC. C'est aussi lui qui le met à jour.
action-check-updates = Vérifier à nouveau
notification-app-update = Patina { $version } est prêt à être installé.
action-update-now = Mettre à jour
action-update-later = Plus tard
action-whats-new = Voir les nouveautés
action-cancel-update = Annuler la mise à jour
action-update-after-game = Mettre à jour à la fermeture du jeu
action-repair-patina = Réparer Patina
action-open-download-page = Ouvrir la page de téléchargement
action-open-update-log = Ouvrir le journal des mises à jour
action-show-progress = Afficher la progression
app-update-ready-title = Patina { $version } est prêt
app-update-ready-text = Vous avez Patina { $current }. Patina télécharge la mise à jour, se ferme et se rouvre tout seul. Votre bibliothèque et vos réglages ne changent pas.
app-update-busy-title = Mise à jour de Patina
app-update-progress = Progression de la mise à jour
app-update-steps = Étapes de la mise à jour
app-update-step-downloading = Télécharger
app-update-step-checking = Vérifier la nouvelle version
app-update-step-installing = Installer
app-update-step-restarting = Redémarrer Patina
app-update-step-done = Terminé
app-update-amount = { $received } sur { $total }
app-update-percent = { $percent } %
app-update-by-itself = Patina se ferme et se rouvre tout seul. Vous n'avez rien à faire.
app-update-restarting-now = Patina se ferme maintenant et se rouvre tout seul dans quelques secondes.
app-update-waiting-title = Patina se met à jour après votre jeu
app-update-waiting-text = La mise à jour commence toute seule à la fermeture du jeu. Vous pouvez fermer ce message.
app-update-failed-title = Patina n'a pas été mis à jour
app-update-unchanged = Votre version de Patina fonctionne toujours. Rien n'y a été modifié.
app-update-not-undone-title = Patina n'a pas pu revenir en arrière
app-update-repair-failed-title = Patina n'a pas été réparé
app-update-still-missing = Patina fonctionne jusqu'à sa fermeture. Réparez-le avant, ou téléchargez-le à nouveau.
app-update-failure-offline = Patina n'a pas pu joindre le serveur de mise à jour. Vérifiez votre connexion et réessayez.
app-update-failure-damaged = Le téléchargement ne correspond pas à la signature de Patina, qui l'a donc supprimé. Réessayez.
app-update-failure-disk_full = Il n'y a pas assez d'espace libre. Vérifiez que { $needed } sont libres sur le disque qui contient Patina et sa bibliothèque, puis réessayez.
app-update-failure-disk_full-unknown = Il n'y a pas assez d'espace libre. Libérez-en sur le disque qui contient Patina et sa bibliothèque, puis réessayez.
app-update-failure-read_only = Patina ne peut pas modifier le dossier où il se trouve. Déplacez-le dans un dossier à vous, ou téléchargez la nouvelle version vous-même.
app-update-failure-game_running = Un jeu est en cours, Patina n'a donc pas commencé la mise à jour. Il peut la faire à la fermeture du jeu.
app-update-failure-cannot_start = La nouvelle version ne fonctionne pas sur ce PC, Patina ne l'a donc pas installée. Une version suivante fonctionnera peut-être.
app-update-failure-another_patina = Un autre Patina est ouvert. Fermez-le et réessayez.
app-update-failure-busy = Patina installe encore un jeu ou sauvegarde une partie. Réessayez quand c'est terminé.
app-update-failure-cannot_go_back = Cette version n'a pas bien démarré, et Patina n'a pas pu remettre la version précédente. Vous pouvez continuer avec celle-ci. Si elle pose problème, téléchargez Patina et installez-le à nouveau.
app-update-failure-unexpected = Un imprévu a arrêté la mise à jour. Réessayez, et ouvrez le journal des mises à jour si cela continue.
app-update-rolled-back-title = Patina est revenu à la version { $version }
app-update-rolled-back-text = Patina { $failed } n'a pas bien démarré sur ce PC, la version qui fonctionnait est donc revenue. Votre bibliothèque est toujours là.
app-update-rolled-back-next = Patina ne proposera plus la { $failed } de lui-même. Une version suivante corrigera peut-être le problème.
app-update-missing-title = Le fichier de Patina a disparu
app-update-missing-text = Patina fonctionne jusqu'à sa fermeture, mais ne pourra plus démarrer : son fichier a été déplacé ou supprimé. Si vous l'avez déplacé, fermez Patina et ouvrez-le depuis son nouvel emplacement. Sinon, réparez-le maintenant.
app-update-broken-title = Le fichier de Patina est endommagé
app-update-broken-text = Patina fonctionne jusqu'à sa fermeture, mais ne pourra plus démarrer : son fichier est endommagé. Réparez-le maintenant pour le télécharger à nouveau.
app-update-repaired-title = Patina est réparé
app-update-repaired-text = Le fichier de Patina est de nouveau à sa place.

# Personnalisation
action-collections = Collections
action-choose-image = Choisir une image
action-rename = Renommer
action-save-filters = Enregistrer comme collection
action-rename-collection = Renommer la collection
action-delete-collection = Supprimer la collection
edit-game-title = Modifier le jeu
edit-game-help = Vos modifications restent quand les métadonnées sont actualisées. Réinitialiser remet ce que les métadonnées donnaient.
edit-game-name = Nom
edit-game-tags = Étiquettes
edit-game-tags-hint = Séparez les étiquettes par des virgules.
edit-art-heading = Visuels
edit-art-cover = Jaquette
edit-art-hero = Bannière
edit-art-logo = Logo
edit-art-images = Images
collections-for-game = Collections
collections-empty = Aucune collection pour l'instant. Créez-en une ci-dessous.
collections-new = Nouvelle collection
collection-name = Nom
collection-save-title = Enregistrer comme collection
collection-save-help = Une collection intelligente garde ces filtres : les jeux y entrent d'eux-mêmes.
collection-delete-title = Supprimer { $name } ?
collection-delete-help = Les jeux restent dans votre bibliothèque.
collection-empty-title = Cette collection est vide
collection-empty-description = Ajoutez des jeux depuis leur page avec Collections.
filter-collection-label = Collection
filter-all-collections = Toutes les collections
settings-appearance = Apparence
appearance-theme = Thème
appearance-theme-dark = Sombre
appearance-theme-light = Clair
appearance-theme-high_contrast = Contraste élevé
appearance-accent = Couleur d'accent
appearance-accent-help = Pour le focus, l'élément choisi et les liens. Jouer, Installer et Télécharger restent verts.
appearance-accent-sky = Ciel
appearance-accent-violet = Violet
appearance-accent-rose = Rose
appearance-accent-teal = Sarcelle
appearance-imported-themes = Thèmes importés
appearance-imported-help = Un thème est un fichier CSS de jetons de couleur Patina, comme --color-canvas: oklch(0.2 0.03 260); Il s'applique par-dessus le thème choisi plus haut.
appearance-no-themes = Aucun thème importé.
appearance-active-theme = Thème importé utilisé
appearance-no-custom-theme = Aucun
appearance-theme-colours = { $count ->
    [one] { $count } couleur
   *[other] { $count } couleurs
}
appearance-delete-theme = Supprimer { $name }
appearance-import-theme = Importer un thème
appearance-theme-files = Fichiers de thème
section-community = Communauté
section-compatibility = Compatibilité
community-links = Liens
community-link-website = Site officiel
community-link-pc_gaming_wiki = PCGamingWiki
community-link-steam_community = Communauté Steam
community-link-reddit = Chercher sur Reddit
community-link-mod_io = Chercher des mods sur mod.io
community-news = Actualités et notes de mise à jour
community-patch-notes = Notes de mise à jour
community-news-unavailable = Les actualités Steam n'ont pas pu être chargées. Réessayez plus tard.
compat-perfect = Parfait
compat-playable = Jouable
compat-in_game = En jeu, avec des problèmes
compat-menus = Menus seulement
compat-broken = Ne démarre pas
compat-none = Pas encore de données de compatibilité pour ce jeu.
compat-pcsx2-list = Liste de compatibilité de PCSX2 :
compat-depot-unavailable = Les rapports de votre Depot n'ont pas pu être chargés.
compat-no-reports = Personne sur votre Depot n'a encore donné son avis sur ce jeu.
compat-my-report = Votre rapport pour { $emulator }
compat-rating = Comment il tourne
compat-note = Note
compat-note-hint = Réglages qui ont aidé, problèmes constatés
action-share-report = Partager le rapport
action-update-report = Mettre à jour le rapport
section-screenshots = Captures d'écran
screenshots-add = Ajouter des captures
screenshots-empty = Aucune capture pour l'instant
screenshots-empty-help = Les captures Steam de ce jeu s'affichent ici d'elles-mêmes. Ajoutez-en d'autres depuis un dossier.
screenshots-open = Capture du { $date }
screenshots-on-depot = Sur le Depot
screenshots-depot-only = { $count ->
    [one] { $count } capture seulement sur votre Depot
   *[other] { $count } captures seulement sur votre Depot
}
screenshots-depot-unavailable = Les captures de votre Depot n'ont pas pu être listées.
screenshots-from-steam = Cette image appartient à Steam : supprimez-la dans Steam.
action-get-screenshot = La récupérer
action-delete-from-depot = Supprimer du Depot
action-keep-on-depot = Garder sur le Depot
action-show-in-folder = Afficher dans le dossier
action-previous = Précédent
action-next = Suivant
settings-sync-screenshots = Garder les captures sur le Depot
settings-sync-screenshots-hint = Envoie les captures de chaque jeu toutes les 30 minutes, pour que vos autres appareils puissent les récupérer.
settings-backup = Sauvegarde
backup-export = Exporter une sauvegarde
backup-export-help = Un seul fichier avec votre bibliothèque, vos profils, votre historique de jeu, vos collections, vos modifications de métadonnées, vos thèmes et vos réglages. Il ne contient ni clés, ni mots de passe, ni codes PIN, ni liens de Depot, ni dossiers d'installation.
backup-import = Importer une sauvegarde
backup-import-help = Ajoute ce que le fichier contient et qui manque sur cet ordinateur. Rien n'est supprimé ici. Les jeux sans magasin ni dossier de ROM sur cet ordinateur apparaissent non installés jusqu'à ce qu'une analyse les trouve. Redéfinissez les codes PIN des profils après l'import.
backup-files = Sauvegardes Patina
backup-exported = Sauvegarde enregistrée.
backup-imported = Importés : { $games } jeux, { $profiles } profils, { $sessions } sessions de jeu, { $collections } collections et { $edits } modifications.
action-export-backup = Exporter
action-import-backup = Importer
action-decline = Refuser
action-invite = Inviter
action-cancel-invite = Annuler l'invitation
action-add-game = Ajouter le jeu
action-plan-event = Prévoir l'événement
action-cancel-event = Annuler l'événement
section-leaderboard = Classement
leaderboard-title = Classement
leaderboard-metric = Critère
leaderboard-period = Période
leaderboard-metric-playtime = Temps de jeu
leaderboard-metric-achievements = Succès
leaderboard-metric-retro_points = Points RetroAchievements
leaderboard-period-week = 7 derniers jours
leaderboard-period-month = 30 derniers jours
leaderboard-period-all = Depuis le début
leaderboard-empty = Personne à classer pour cette période.
leaderboard-help = Le temps de jeu compte ce que le Depot a vu pendant que Patina tournait. Les succès comptent ceux suivis par le magasin, jamais ceux cochés à la main. Les personnes dont les statistiques vous sont cachées, et les jeux masqués, ne figurent pas.
challenges-title = Défis
challenge-goal-beat = Terminer { $title }
challenge-goal-playtime = Jouer le plus, tous jeux confondus
challenge-goal-playtime-game = Jouer le plus à { $title }
challenge-goal-unlock = Débloquer { $achievement } dans { $title }
challenge-ended = Terminé le { $date }
challenge-ends = Se termine { $date }
challenge-starts = Commence { $date }
challenge-no-results = Personne n'a encore réussi.
challenge-not-started = Les résultats apparaissent au début du défi.
challenge-results = Résultats
challenge-more = { $count ->
    [one] et { $count } autre
   *[other] et { $count } autres
}
privacy-public-page = Page publique
privacy-public-page-hint = Une page web en lecture seule de votre profil sur le Depot, pour les personnes sans Patina. Elle ne montre que les sections ouvertes à tout le Depot, jamais votre présence, vos discussions ni vos jeux masqués. Toute personne qui a le lien peut l'ouvrir, et depuis l'extérieur de votre réseau seulement si le Depot est public.
privacy-public-page-on = Partager une page publique
privacy-public-link = Votre lien
privacy-public-link-once = Copiez-le maintenant : le Depot n'en garde qu'une empreinte, Patina ne peut donc pas le réafficher.
privacy-public-link-hidden = Votre page est active depuis le { $date }. Créez un nouveau lien pour la partager à nouveau ; l'ancien lien cessera de fonctionner.
action-copy-link = Copier le lien
action-copied = Copié
action-new-link = Créer un nouveau lien
action-open-recap = Voir votre année
notification-year-in-review = Votre année { $year } en jeux est prête
recap-label = Bilan de l'année
recap-title = Votre année { $year } en jeux
recap-year = Année
recap-empty-title = Pas encore d'année à revoir
recap-empty-description = Le bilan d'une année s'ouvre le 1er décembre, avec les jeux lancés par Patina cette année-là.
recap-progress = Partie { $current } sur { $total }
recap-step = { $current } / { $total }
recap-playtime = Temps de jeu
recap-games-played = { $count ->
    [one] jeu lancé
   *[other] jeux lancés
}
recap-days-played = { $count ->
    [one] jour avec une session
   *[other] jours avec une session
}
recap-top-games = Les plus joués
recap-highlights = Temps forts
recap-top-platform = Plateforme favorite, { $playtime }
recap-busiest-month = Mois le plus actif, { $playtime }
recap-sessions = { $count ->
    [one] session
   *[other] sessions
}
recap-beaten = { $count ->
    [one] { $count } jeu terminé
   *[other] { $count } jeux terminés
}
recap-taste = Vos goûts cette année
recap-genre-new = Nouveau cette année
recap-genre-before = { $playtime } l'année d'avant
recap-together = Avec votre Depot
recap-together-empty = Pas de session entre amis ni de succès rare sur le Depot cette année.
recap-played-with = La personne avec qui vous avez le plus joué, { $playtime } ensemble
recap-rarest = Succès le plus rare, dans { $game } : { $count } personnes sur { $players } du Depot l'ont
recap-depot = L'année du Depot
recap-players = { $count ->
    [one] personne a joué
   *[other] personnes ont joué
}
recap-new-games = { $count ->
    [one] nouveau jeu
   *[other] nouveaux jeux
}
recap-requests = { $count ->
    [one] demande satisfaite
   *[other] demandes satisfaites
}
recap-depot-most-played = Les plus joués
recap-depot-most-active = Le plus de temps de jeu
recap-depot-together = Joués ensemble
recap-depot-game = { $playtime }, { $count ->
    [one] { $count } personne
   *[other] { $count } personnes
}
recap-depot-privacy = Seules les personnes qui partagent leurs statistiques avec tout le Depot comptent ici.
recap-share = Partager votre année
recap-share-hint = Copiez-le et envoyez-le à qui vous voulez.
recap-post-top = Mon année { $year } en jeux : { $playtime } de jeu, surtout sur { $title }.
recap-post = Mon année { $year } en jeux : { $playtime } de jeu.
recap-shared = Copié
settings-clips = Clips
section-clips = Clips
clips-hint = Pendant une partie, Patina garde les derniers instants dans une mémoire tampon et les enregistre en clip à votre demande ou quand vous débloquez un succès. Les clips restent sur cet ordinateur.
clips-recorder = Enregistreur
clips-gsr-system = gpu-screen-recorder est installé. Il encode avec votre carte graphique.
clips-gsr-flatpak = gpu-screen-recorder est installé depuis Flatpak. Il encode avec votre carte graphique.
clips-ffmpeg-patina = FFmpeg est installé pour Patina. Il encode avec les cartes graphiques NVIDIA ou AMD.
clips-ffmpeg-system = Le FFmpeg de cet ordinateur est utilisé. Il encode avec les cartes graphiques NVIDIA ou AMD.
clips-missing-linux = Installez gpu-screen-recorder (pacman -S gpu-screen-recorder, ou com.dec05eba.gpu_screen_recorder depuis Flathub), puis revenez ici.
clips-missing-windows = Les clips ont besoin de FFmpeg. Patina peut le télécharger et le vérifier avant usage.
clips-install-ffmpeg = Télécharger FFmpeg
clips-enabled = Garder une mémoire tampon pendant les parties
clips-enabled-hint = Enregistre l'écran pendant qu'un jeu tourne et ne garde que les dernières secondes, jusqu'à ce que vous les enregistriez.
clips-length = Durée des clips
clips-seconds = { $count ->
    [one] { $count } seconde
   *[other] { $count } secondes
}
clips-on-achievement = Enregistrer un clip à chaque succès
clips-on-achievement-hint = Pour les jeux Steam, avec votre clé Steam Web API définie dans Métadonnées.
clips-audio = Enregistrer le son du jeu
clips-audio-hint = Sous Linux. Les clips sous Windows n'ont pas encore de son.
clips-hotkey = Raccourci pour enregistrer un clip
clips-hotkey-hint = Par exemple Alt+F10. Sous Wayland, ajoutez dans les réglages de votre bureau un raccourci qui lance Patina (son programme ou son AppImage) avec --save-clip.
clips-empty-title = Aucun clip pour l'instant
clips-empty-description = Activez la mémoire tampon dans Paramètres, Clips, puis enregistrez un clip pendant une partie.
clips-trigger-hotkey = Raccourci
clips-trigger-achievement = Succès
clips-trigger-overlay = Superposition
clips-delete = Supprimer le clip
settings-overlay-clips = Superposition et clips
overlay-settings = Superposition en jeu
overlay-settings-hint = Affiche votre temps de jeu, vos amis en ligne et des boutons pour les clips et les captures par-dessus le jeu en cours. Sous Linux, elle s'affiche dans une session gamescope, comme le mode jeu du Steam Deck ou la session de Patina ; ailleurs, une notification la résume.
overlay-enabled = Ouvrir la superposition pendant les parties
overlay-hotkey = Raccourci de la superposition
overlay-hotkey-hint = Par exemple Alt+F9. Le bouton Home d'une manette l'ouvre aussi. Sous Wayland, ajoutez dans les réglages de votre bureau un raccourci qui lance Patina avec --overlay.
overlay-no-game = Aucun jeu en cours.
overlay-playing-for = En jeu depuis { $time }
overlay-friends = Amis en ligne
overlay-no-friends = Aucun ami en ligne
overlay-save-clip = Enregistrer un clip
overlay-clip-saved = Clip enregistré
overlay-screenshot = Prendre une capture
overlay-close = Fermer
overlay-injection = Afficher la superposition dans le jeu
overlay-injection-hint = Pour les jeux en plein écran exclusif, où aucune fenêtre ne peut s'afficher par-dessus. Patina charge sa superposition dans le jeu pendant la partie. Seulement pour ce jeu, et seulement pour les jeux sans anti-triche.
overlay-injection-anti-cheat = { $name } protège ce jeu : Patina n'affiche donc jamais rien dans ce jeu. La fenêtre de superposition ou une notification s'affiche à la place.
store-plugin = Extension
settings-plugins = Extensions
plugins-hint = Les extensions ajoutent des sources de bibliothèque et des fournisseurs de métadonnées. Une extension s'exécute isolée : elle ne lit aucun fichier de cet ordinateur et n'accède qu'aux sites que vous autorisez. Installez-en une depuis un dossier contenant plugin.json et plugin.wasm.
plugins-install = Installer depuis un dossier
plugins-empty-title = Aucune extension
plugins-empty-description = Les extensions installées s'affichent ici, désactivées jusqu'à ce que vous autorisiez ce à quoi elles accèdent.
plugins-kind-library-source = Source de bibliothèque
plugins-kind-metadata-provider = Fournisseur de métadonnées
plugins-remove = Supprimer { $name }
plugins-needs-approval = À autoriser
plugins-review = Voir les autorisations
plugins-enabled = Activée
plugins-last-error = La dernière exécution a échoué : { $error }
plugins-approve-title = Autoriser { $name } ?
plugins-approve-hint = L'extension ne s'exécute qu'avec ce qui est listé ici. Une mise à jour qui demande davantage la désactive jusqu'à une nouvelle autorisation.
plugins-no-access = Elle n'accède à aucun site et n'ouvre rien.
plugins-hosts = Sites auxquels elle peut accéder
plugins-launch-schemes = Liens que ses jeux peuvent ouvrir
plugins-approve = Autoriser et activer
section-mods = Mods
mods-hint = Patina présente les mods activés au jeu quand il le lance ; le dossier du jeu n'est jamais modifié. Tant que des mods sont actifs, les fichiers que le jeu écrit dans son dossier sont gardés avec le profil de mods.
mods-empty = Aucun mod pour l'instant
mods-empty-hint = Ajoutez un mod depuis un fichier .zip ou .7z téléchargé.
mods-add = Ajouter un mod
mods-pick = Choisir le fichier
mods-archive = Archive de mod
mods-subfolder = Dossier du jeu pour le mod
mods-subfolder-hint = Laissez vide si l'archive reprend le dossier du jeu. Certains jeux chargent les mods depuis un dossier comme Data.
mods-files = { $count ->
    [one] 1 fichier
   *[other] { $count } fichiers
}
mods-overrides = { $count ->
    [one] Remplace 1 fichier
   *[other] Remplace { $count } fichiers
}
mods-overridden = { $count ->
    [one] 1 fichier remplacé par un mod chargé après
   *[other] { $count } fichiers remplacés par des mods chargés après
}
mods-move-up = Charger plus tôt
mods-move-down = Charger plus tard
mods-remove = Retirer { $name }
mods-profile = Profil de mods
mods-profile-new = Nouveau profil
mods-profile-rename = Renommer le profil
mods-profile-delete = Supprimer le profil
mods-profile-name = Nom du profil
mods-conflicts = { $count ->
    [one] 1 fichier vient de plusieurs mods
   *[other] { $count } fichiers viennent de plusieurs mods
}
mods-conflict-line = { $path } : de { $name }
mods-steam-hint = Steam lance ce jeu. Pour y jouer avec ses mods, collez ceci dans les options de lancement du jeu dans Steam (Propriétés, Général).
mods-copy = Copier
mods-copied = Copié
mods-not-installed = Installez le jeu pour ajouter des mods.
mods-emulated = Patina ajoute des mods aux jeux Switch dotés d'un identifiant de titre (Eden, Ryubing, Citron) et des packs de textures aux jeux PS2 (PCSX2).
mods-store-client = L'application d'une autre boutique lance ce jeu, Patina ne peut donc pas lui appliquer de mods.
mods-anti-cheat = Ce jeu utilise un anti-triche. Patina ne lui applique pas de mods : des fichiers de jeu modifiés peuvent faire bannir un compte.
mods-unsupported = Ce système ne permet pas à Patina de présenter des mods aux jeux. Sous Linux, les espaces de noms utilisateur doivent être autorisés. Sous Windows, réinstallez Patina pour restaurer ses fichiers de mods.
mods-browse-modio = Parcourir mod.io
metadata-modio-help = Trouvez et installez des mods depuis mod.io sur les pages de jeu. Utilise votre propre clé d'API en lecture seule.
modio-title = Mods sur mod.io
modio-no-key = mod.io demande une clé
modio-no-key-hint = Patina trouve les mods de mod.io avec la clé de votre Depot lié, ou avec la vôtre, enregistrée dans le trousseau du système.
modio-open-settings = Ouvrir les paramètres
modio-no-game = Ce jeu n'est pas sur mod.io
modio-no-game-hint = Aucun jeu sur mod.io ne porte ce nom. Vous pouvez toujours ajouter des mods depuis des fichiers.
modio-pick-game = Choisissez ce jeu sur mod.io :
modio-search = Rechercher des mods pour { $game }
modio-search-action = Rechercher
modio-no-results = Aucun mod trouvé
modio-downloads = { $count ->
    [one] 1 téléchargement
   *[other] { $count } téléchargements
}
modio-installed = Installé
modio-page = Page
modio-open-page = Ouvrir la page mod.io de { $name }
modio-install = Installer
modio-update = Mettre à jour
nexus-signed-in-as = Connecté en tant que { $name }
nexus-premium = Premium
nexus-sign-in = Se connecter
nexus-sign-out = Se déconnecter
nexus-sign-in-hint = Connectez-vous pour installer des mods avec le bouton « Mod manager download » de Nexus Mods.
nexus-sign-in-waiting = Terminez la connexion dans votre navigateur.
nexus-download-hint = Dans l'onglet Files d'un mod, choisissez « Mod manager download » : Patina installe le fichier ici.
nexus-open = Ouvrir { $game } sur Nexus Mods
nexus-no-game = Ce jeu n'est pas sur Nexus Mods.
nexus-pick-game = Choisissez ce jeu sur Nexus Mods :
mods-hint-emulated = Patina place les mods activés dans le dossier de mods de l'émulateur pour ce jeu quand il le lance, dans un dossier nommé Patina. Les mods s'appliquent avec les émulateurs installés par Patina.
mods-cheats-hint = Les codes de triche restent désactivés tant que vous ne les activez pas, et ne s'appliquent jamais en jeu en réseau. Dans Eden et Citron, activez aussi le code dans les propriétés du jeu.
mods-cheat = Triche
mods-add-emulated-hint = Choisissez un .zip ou .7z avec des dossiers romfs, exefs ou cheats pour les jeux Switch, ou des textures de remplacement pour les jeux PS2.
modpacks-title = Modpacks
modpacks-share = Partager ce profil
modpacks-empty = Aucun modpack pour l'instant
modpacks-empty-hint = Partagez votre profil de mods pour que les personnes de ce Depot installent les mêmes mods dans le même ordre.
modpacks-positive = Recommandé
modpacks-negative = Pas recommandé
modpacks-by = Par { $name }
modpacks-mod-count = { $count ->
    [one] 1 mod
   *[other] { $count } mods
}
modpacks-game-version = Jeu { $version }
modpacks-view = Voir
modpacks-details = Modpack
modpacks-install = Installer
modpacks-install-hint = Patina télécharge chaque mod depuis mod.io ou Nexus Mods avec vos propres comptes et ajoute un profil avec l'ordre de chargement du modpack.
modpacks-rate-up = Recommander ({ $count })
modpacks-rate-down = Pas pour moi ({ $count })
modpacks-delete = Supprimer le modpack
modpacks-mods = { $count ->
    [one] 1 mod, dans l'ordre de chargement
   *[other] { $count } mods, dans l'ordre de chargement
}
modpacks-mod-off = Désactivé
modpacks-comments = { $count ->
    [0] Commentaires
    [one] 1 commentaire
   *[other] { $count } commentaires
}
modpacks-installed = { $count } mods installés dans le profil { $profile }.
modpacks-to-open-hint = Nexus Mods ne permet qu'aux comptes Premium de télécharger sans son site. Ouvrez chaque mod et choisissez « Mod manager download » : Patina l'ajoute ici.
modpacks-open-nexus = Ouvrir sur Nexus Mods
modpacks-failed = { $name } : { $reason }
modpacks-share-title = Partager ce profil
modpacks-share-hint = { $count ->
    [one] Partage 1 mod par sa page mod.io ou Nexus Mods, jamais les fichiers.
   *[other] Partage { $count } mods par leurs pages mod.io ou Nexus Mods, jamais les fichiers.
}
modpacks-left-out = Ajoutés depuis un fichier, donc non partagés : { $names }
modpacks-nothing-to-share = Rien à partager
modpacks-nothing-to-share-hint = Installez des mods depuis mod.io ou Nexus Mods dans ce profil pour le partager. Les mods ajoutés depuis un fichier ne se partagent pas.
modpacks-replaces = Publier comme
modpacks-new = Un nouveau modpack
modpacks-name = Nom
modpacks-description = Description
modpacks-config-files = Fichiers de configuration
modpacks-config-files-hint = Des fichiers texte du dossier du jeu, comme des .ini, que le modpack met en place.
modpacks-add-config = Ajouter des fichiers de configuration
modpacks-remove-config = Retirer ce fichier
modpacks-pick-config = Choisir des fichiers de configuration
modpacks-publish = Partager

## Données d'émulateur partagées sur la page du jeu
section-emulator-data = Données d'émulateur
emulator-data-hardware = { $emulator } sur cet ordinateur : { $preset }, { $gpu }
emulator-data-gpu-unknown = GPU inconnu
emulator-data-preset-steam_deck = Steam Deck
emulator-data-preset-low_end = PC modeste
emulator-data-preset-high_end = PC puissant
emulator-data-preset-any = Tout ordinateur
emulator-data-by = Partagé par { $name }
emulator-data-system-copy = Cet émulateur a été installé hors de Patina, qui ne touche donc pas à ses fichiers. Installez-le depuis les Paramètres pour partager caches et réglages.
emulator-data-cache-title = Cache de shaders
emulator-data-cache-share = Partager mon cache
emulator-data-cache-shared = Votre cache est sur le Depot.
emulator-data-cache-restore = Remettre mon cache
emulator-data-cache-unsupported = Cet émulateur ne garde pas de cache de shaders par jeu.
emulator-data-cache-local = Votre cache : { $size }
emulator-data-cache-local-empty = Pas encore de cache. Jouez une fois pour en créer un.
emulator-data-cache-gpu-specific = Pour votre GPU seulement
emulator-data-cache-empty = Aucun cache partagé
emulator-data-cache-empty-hint = Personne n'a partagé de cache créé avec la version { $version } qui fonctionne avec votre GPU.
emulator-data-cache-mine = Votre cache
emulator-data-cache-any-gpu = Tout GPU
emulator-data-cache-delete = Supprimer ce cache
emulator-data-cache-install = Télécharger
emulator-data-cache-installed = Installé. Votre ancien cache a été sauvegardé.
emulator-data-settings-title = Réglages de l'émulateur
emulator-data-settings-share = Partager des réglages
emulator-data-settings-edit = Modifier les réglages
emulator-data-settings-delete = Supprimer ces réglages
emulator-data-settings-unsupported = Patina ne peut pas changer les réglages de cet émulateur par jeu.
emulator-data-settings-active = Réglages utilisés : { $title }
emulator-data-settings-active-hint = Activés { $when }. Ils s'appliquent pendant que ce jeu tourne, puis vos propres réglages reviennent.
emulator-data-settings-turn-off = Désactiver
emulator-data-settings-empty = Aucun réglage partagé
emulator-data-settings-empty-hint = Partagez les réglages qui marchent pour vous, pour que d'autres partent de là.
emulator-data-settings-mine = Vos réglages
emulator-data-settings-use = Utiliser
emulator-data-settings-in-use = Utilisés
emulator-data-rate-up = Fonctionne bien, { $count } pour l'instant
emulator-data-rate-down = Ne fonctionne pas, { $count } pour l'instant
emulator-data-settings-form-hint = Écrivez les réglages comme dans le fichier de réglages de l'émulateur : une ligne [section], puis des lignes clé = valeur. Ajoutez une variante par type d'ordinateur s'ils diffèrent.
emulator-data-settings-name = Nom
emulator-data-settings-notes = Notes
emulator-data-settings-variant = Variante
emulator-data-settings-preset = Ordinateur
emulator-data-settings-values = Réglages
emulator-data-settings-values-placeholder = [Renderer]
    resolution_setup = 3
emulator-data-settings-remove-variant = Retirer cette variante
emulator-data-settings-add-variant = Ajouter une variante
emulator-data-settings-duplicate-preset = Chaque type d'ordinateur ne peut avoir qu'une variante.
emulator-data-settings-save = Enregistrer
emulator-data-settings-publish = Partager

## Performances sur la page du jeu et dans les paramètres
section-performance = Performances
performance-can-run = Puis-je le faire tourner ?
performance-can-run-unknown = Aucune configuration requise publiée à comparer avec cet ordinateur.
performance-can-run-part = Composant
performance-can-run-minimum = Minimum
performance-can-run-recommended = Recommandé
performance-can-run-mine = Cet ordinateur
performance-can-run-from-steam = D'après la page Steam du jeu. Seule la mémoire est vérifiée ; comparez vous-même le processeur et la carte graphique.
performance-can-run-from-emulator = Ce que demande { $emulator }. Les besoins varient beaucoup d'un jeu à l'autre.
performance-can-run-open-source = Ouvrir la liste
performance-status-recommended = Recommandé
performance-status-minimum = Minimum
performance-status-below = Sous le minimum
performance-status-unknown = Non vérifié
performance-part-os = Système
performance-part-processor = Processeur
performance-part-memory = Mémoire
performance-part-graphics = Graphismes
performance-part-storage = Stockage
performance-part-threads = Threads du processeur
performance-part-instruction_set = Jeu d'instructions
performance-part-other = Autre
performance-reports = Rapports de session
performance-reports-empty = Aucun rapport de session
performance-reports-empty-hint = Jouez une minute ou plus et un rapport apparaît ici.
performance-reports-off-hint = Activez les rapports de session dans les Paramètres, et installez MangoHud si vous ne l'avez pas.
performance-reports-open-settings = Ouvrir les paramètres
performance-reports-earlier = Rapports
performance-report-when = { $when }, { $minutes } min
performance-report-delete = Supprimer ce rapport
performance-report-share = Partager
performance-report-shared = Partagé
performance-report-summary = { $average } IPS en moyenne, { $low } IPS au 1 % bas
performance-average = IPS moyennes
performance-low = IPS 1 % bas
performance-stutters = Saccades
performance-hottest = CPU / GPU au plus chaud
performance-temperature = { $degrees } °C
performance-fps = { $fps } IPS
performance-chart-label = Fréquence d'images sur la session, de { $low } à { $peak } IPS
performance-chart-point = { $fps } IPS à { $minutes } min
performance-chart-start = Début
performance-chart-average = Ligne pointillée : { $fps } IPS en moyenne
performance-chart-end = { $minutes } min
performance-community = Sur d'autres ordinateurs
performance-community-empty = Aucun rapport partagé
performance-community-empty-hint = Partagez un rapport de session pour montrer aux autres comment le jeu tourne chez vous.
performance-community-with-settings = { $device }, réglages { $settings }
performance-community-count = { $count ->
    [one] 1 rapport
   *[other] { $count } rapports
}
performance-settings = Performances
performance-settings-hint = MangoHud affiche la fréquence d'images dans les jeux lancés par Patina et enregistre chaque session pour un rapport sur la page du jeu. Il est chargé dans le jeu : laissez-le désactivé pour les jeux qui le refusent.
performance-mangohud-system = MangoHud est installé sur ce système.
performance-mangohud-patina = MangoHud { $version } de Patina est installé.
performance-mangohud-missing = MangoHud n'est pas installé.
performance-mangohud-install = Installer MangoHud { $version }
performance-overlay = Afficher la fréquence d'images en jeu
performance-overlay-hint = IPS, temps d'image, CPU, GPU, mémoire et températures par-dessus le jeu.
performance-reports-setting = Garder les rapports de session
performance-reports-setting-hint = Enregistre chaque image pendant que vous jouez, puis garde un résumé et supprime l'enregistrement.

## Badges, niveaux et objectifs
progression-title = Niveau et badges
progression-level = Niveau { $level }
progression-xp = { $xp } / { $needed } XP
progression-to-next = Progression vers le niveau { $level }
progression-today = Aujourd'hui : { $xp } XP de jeu sur { $cap }. Les sessions avec triches ou suivi en pause ne rapportent rien.
progression-no-badges = Aucun badge pour l'instant.
badge-tier = Palier { $tier }
badge-complete = Tous les paliers sont atteints.
badge-retro_beaten = Finisseur rétro
badge-retro_beaten-next = Terminer { $target } jeux sur console
badge-platforms_played = Globe-trotteur
badge-platforms_played-next = Jouer sur { $target } plateformes
badge-played_together = Mieux à plusieurs
badge-played_together-next = Jouer { $target } heures avec des amis
badge-games_beaten = Complétionniste
badge-games_beaten-next = Terminer { $target } jeux
badge-hours_played = Assidu
badge-hours_played-next = Jouer { $target } heures
goals-title = Objectifs
goals-empty = Aucun objectif
goals-empty-hint = Fixez-vous un objectif, comme terminer 12 jeux cette année.
goal-add = Ajouter un objectif
goal-delete = Supprimer cet objectif
goal-kind = Objectif
goal-kind-beat_games = Terminer des jeux
goal-kind-play_hours = Jouer des heures
goal-kind-play_new_games = Essayer de nouveaux jeux
goal-target = Combien
goal-period = Quand
goal-period-year = Cette année
goal-period-month = Ce mois-ci
goal-period-custom = Choisir les dates
goal-from = Du
goal-to = Au
goal-beat_games = Terminer { $target } jeux
goal-play_hours = Jouer { $target } heures
goal-play_new_games = Essayer { $target } nouveaux jeux
goal-progress = { $progress } / { $target }
goal-dates = Du { $start } au { $end }
recap-goals = { $done } objectifs atteints sur { $count }

## Scripts de lancement
launch-scripts = Scripts
launch-scripts-help = Programmes que cet ordinateur lance autour du jeu, par exemple pour changer d'affichage. Ils restent sur cet ordinateur : ils ne sont jamais sauvegardés, partagés ni repris du Depot.
launch-script-before = Avant le lancement du jeu
launch-script-before-help = Patina l'attend, jusqu'à deux minutes. S'il échoue, le jeu ne démarre pas.
launch-script-after = Après la fermeture du jeu
launch-script-after-help = Se lance une fois le jeu fermé, jusqu'à deux minutes.
launch-script-program = Programme
launch-script-none = Aucun script
launch-script-pick = Choisir un programme
launch-script-clear = Retirer ce script
launch-scripts-saved = Scripts enregistrés.

## Combinaisons de la manette
combo-title = Combinaisons de la manette
combo-description = Boutons maintenus ensemble dans les jeux émulés. PCSX2 et RetroArch installés par Patina sauvegardent, chargent et prennent des captures ; tous les émulateurs se ferment quand la combinaison pour quitter est maintenue une seconde.
combo-quit = Quitter le jeu
combo-save_state = Sauvegarder un état
combo-load_state = Charger un état
combo-screenshot = Prendre une capture
combo-button = Bouton { $number }
combo-button-none = Aucun
combo-off = Désactivée.
combo-needs-two = Choisissez un deuxième bouton.
combo-help = Une combinaison ne peut pas faire partie d'une autre : Select et Start ne peuvent pas aussi commencer une combinaison de trois boutons.
combo-game-own = Utiliser des combinaisons pour ce jeu
combo-game-own-hint = Sinon, celles de Paramètres, Émulateurs s'appliquent.
pad-button-back = Select
pad-button-start = Start
pad-button-guide = Home
pad-button-south = A (bas)
pad-button-east = B (droite)
pad-button-west = X (gauche)
pad-button-north = Y (haut)
pad-button-left_shoulder = L1
pad-button-right_shoulder = R1
pad-button-left_trigger = L2
pad-button-right_trigger = R2
pad-button-left_stick = L3
pad-button-right_stick = R3
pad-button-dpad_up = Croix haut
pad-button-dpad_down = Croix bas
pad-button-dpad_left = Croix gauche
pad-button-dpad_right = Croix droite

## Remappage de la manette
section-controller = Manette
remap-problem-no_uinput_access = Patina ne peut pas créer de manette virtuelle ici. Installez les règles des manettes Steam de votre distribution (steam-devices) ou autorisez votre utilisateur à écrire dans /dev/uinput, puis redémarrez Patina.
remap-problem-no_driver_chosen = Le remappage sous Windows demande un pilote de manette virtuelle. Choisissez-en un dans les paramètres.
remap-problem-driver_missing = ViGEmBus est choisi mais ne répond pas. Installez-le, puis redémarrez Patina.
remap-problem-not_this_platform = Le remappage n'est pas disponible sur ce système.
remap-open-settings = Ouvrir les paramètres
remap-no-pads = Aucune manette n'est connectée.
remap-windows-both-pads = Windows montre encore votre vraie manette aux jeux, à côté de la virtuelle. Si un jeu lit les deux, choisissez la deuxième manette dans le jeu, ou masquez la vraie avec HidHide.
remap-default-title = Ma disposition
remap-set-default = Par défaut
remap-set-numbered = Ensemble { $number }
remap-empty = Aucune disposition pour ce jeu
remap-empty-hint = Une disposition change l'effet de chaque bouton pendant que Patina lance le jeu, avec des ensembles d'actions, le gyroscope et des raccourcis clavier.
remap-create = Créer une disposition
remap-title = Nom de la disposition
remap-enabled = Utiliser en jeu
remap-set = Ensemble d'actions
remap-set-name = Nom de l'ensemble
remap-set-add = Ajouter un ensemble
remap-set-remove = Retirer cet ensemble
remap-bindings = Boutons
remap-bindings-hint = Les boutons absents de la liste gardent leur rôle. Le premier ensemble est actif au lancement du jeu.
remap-binding-add = Changer un bouton
remap-binding-remove = Rétablir ce bouton
remap-from = Bouton
remap-to = Effet
remap-kind-button = Un autre bouton
remap-kind-keys = Touches du clavier
remap-kind-mouse = Un bouton de souris
remap-kind-action_set = Changer d'ensemble
remap-kind-disabled = Rien
remap-target-button = Bouton
remap-target-mouse = Bouton de souris
remap-target-set = Ensemble
remap-set-held = Seulement en maintenant
remap-key = Touche { $number }
remap-mouse-left = Gauche
remap-mouse-right = Droit
remap-mouse-middle = Milieu
remap-key-escape = Échap
remap-key-enter = Entrée
remap-key-space = Espace
remap-key-tab = Tab
remap-key-backspace = Retour arrière
remap-key-up = Flèche haut
remap-key-down = Flèche bas
remap-key-left = Flèche gauche
remap-key-right = Flèche droite
remap-key-left_shift = Maj
remap-key-left_ctrl = Ctrl
remap-key-left_alt = Alt
remap-key-page_up = Page précédente
remap-key-page_down = Page suivante
remap-key-home = Début
remap-key-end = Fin
remap-key-insert = Inser
remap-key-delete = Suppr
remap-gyro = Gyroscope
remap-gyro-mode = Tourner la manette
remap-gyro-off = Ne fait rien
remap-gyro-mouse = Déplace la souris
remap-gyro-right_stick = Déplace le stick droit
remap-gyro-sensitivity = Sensibilité
remap-gyro-hold = Actif
remap-gyro-always = Toujours
remap-gyro-invert = Inverser haut et bas
remap-share = Partager sur le Depot
remap-share-hint = Tout le monde sur votre Depot peut l'utiliser et la noter. Enregistrez d'abord vos changements.
remap-share-notes = Notes
remap-delete = Supprimer la disposition
remap-shared = Dispositions partagées
remap-shared-empty = Personne n'a encore partagé de disposition pour ce jeu.
remap-shared-mine = Partagée par vous
remap-shared-by = Par { $name }
remap-shared-use = Utiliser
remap-shared-delete = Supprimer du Depot
controller-family-xbox = Xbox
controller-family-play_station = PlayStation
controller-family-nintendo = Nintendo
controller-family-steam_deck = Steam Deck
controller-family-other = Autre manette
gamepad-driver = Manette virtuelle
gamepad-driver-label = Pilote pour le remappage de la manette
gamepad-driver-hint = ViGEmBus n'est plus maintenu par ses auteurs ; installez-le vous-même si vous voulez le remappage. Sans pilote, les dispositions ne s'appliquent pas.
gamepad-driver-none = Aucun
gamepad-driver-vigem = ViGEmBus

## Plusieurs versions
section-versions = Versions
versions-only-one = Une seule copie est installée.
versions-play = Copie à lancer
versions-play-hint = Jouer lance cette copie. Les sauvegardes rangées hors du dossier du jeu sont communes à toutes les copies.
versions-play-default = La copie principale
versions-depot = Autres builds sur le Depot
versions-depot-empty = Le Depot ne garde aucun build plus ancien de ce jeu.
versions-unnamed = Build sans nom
versions-install = Installer cette version
versions-queued = Ajouté aux téléchargements. Elle s'installe à côté de la copie principale et n'est jamais mise à jour.

## Que jouer
picker-open = À quoi jouer ?
picker-title = À quoi jouer ?
picker-mood = Envie
picker-mood-relaxed = Détente
picker-mood-intense = Intense
picker-mood-story = Histoire
picker-mood-competitive = Compétition
picker-time = Temps disponible
picker-time-any = Sans limite
picker-time-minutes = { $minutes ->
    [120] 2 heures
   *[other] { $minutes } minutes
}
picker-players = Joueurs
picker-players-any = Peu importe
picker-players-solo = Seul
picker-players-together = À plusieurs
picker-suggest = Proposer des jeux
picker-reroll = Relancer
picker-not-tonight = Pas ce soir
picker-empty-title = Rien ne correspond
picker-empty-description = Essayez une autre envie ou plus de temps. Les jeux terminés ou abandonnés sont exclus.
picker-reason-fits_mood = Correspond à l'envie
picker-reason-fits_time = Environ { $minutes } min par session
picker-reason-playing = En cours
picker-reason-backlog = À jouer
picker-reason-installed = Installé
roulette-open = Roulette des jeux à jouer
roulette-title = Roulette des jeux à jouer
roulette-description = Un jeu au hasard parmi vos jeux à jouer : ceux marqués à jouer, sinon ceux à peine lancés.
roulette-spin = Lancer
roulette-spin-again = Relancer
roulette-empty-title = Aucun jeu à jouer
roulette-empty-description = Chaque jeu a été joué ou terminé. Marquez des jeux à jouer depuis leur page.
home-short-sessions = J'ai { $minutes } minutes
home-quick = Sessions courtes, { $minutes } minutes ou moins
filter-short-sessions = Sessions de { $minutes } min ou moins

## Reprise rapide
quick-resume-saved = Enregistré { $when }
quick-resume-delete = Supprimer l'état de reprise rapide

## Patchs de ROM
section-rom-patches = Patchs
rom-patches-description = Traductions de fans et romhacks en IPS, BPS, UPS ou xdelta. Patina lance une copie patchée et ne modifie jamais votre fichier de jeu.
rom-patches-empty = Aucun patch ajouté
rom-patches-play = Version à lancer
rom-patches-original = Le jeu original
rom-patches-add = Ajouter un patch
rom-patches-filter = Patchs de ROM
rom-patches-added = Ajouté le { $date }
rom-patches-delete = Retirer { $name }
error-wrong_base_rom = Ce patch est fait pour une autre version du jeu. Trouvez le patch de votre copie, ou la copie que le patch demande.

## Filtres d'affichage
display-filters = Filtres d'affichage
display-filters-description = Un rendu pour les jeux de chaque plateforme dans RetroArch : pixels nets, téléviseur cathodique ou écran de console portable, avec un cadre autour de l'image si vous le souhaitez. Chaque jeu peut le désactiver.
display-filters-needs-retroarch = Installez RetroArch depuis Patina pour utiliser les filtres d'affichage.
display-filters-pack-installed = Shaders installés
display-filters-pack-install = Télécharger les shaders, environ 55 Mo
display-filters-preset-for = Filtre d'affichage pour { $platform }
display-filters-frame = Cadre
display-preset-none = Aucun
display-preset-sharp = Net
display-preset-crt = Cathodique
display-preset-handheld_lcd = Écran portable
display-filter-game = Filtre { $preset }
display-filter-game-hint = Réglé pour tous les jeux { $platform } dans les réglages des émulateurs.

section-save-states = Sauvegardes instantanées entre amis
save-states-description = Envoyez une de vos sauvegardes instantanées à un ami, ou reprenez là où un ami s'est arrêté. Une sauvegarde reçue va dans un emplacement libre et ne remplace jamais les vôtres.
save-states-unsupported = Le partage de sauvegardes instantanées fonctionne avec RetroArch et PCSX2 installés par Patina.
save-states-none-local = Vous n'avez pas encore de sauvegarde instantanée pour ce jeu. Créez-en une dans l'émulateur pour l'envoyer.
save-states-no-friends = Ajoutez un ami sur le Depot pour lui envoyer des sauvegardes instantanées.
save-states-file = Sauvegarde instantanée
save-states-friend = Ami
save-states-note = Note
save-states-note-placeholder = Où vous en êtes dans le jeu
save-states-send = Envoyer à un ami
save-states-sent = Envoyée.
save-states-received = Reçues
save-states-empty = Aucune sauvegarde instantanée d'amis pour ce jeu
save-states-from = De { $name }
save-states-to = À { $name }
save-states-use = Utiliser
save-states-installed = Enregistrée sous { $file }. Chargez-la depuis les emplacements de l'émulateur.
save-states-delete = Retirer la sauvegarde de { $name }
save-states-take-back = Reprendre la sauvegarde envoyée à { $name }
save-states-sent-list = Envoyées
save-states-other-emulator = Créée dans un autre émulateur : elle ne peut pas être utilisée ici.
save-states-other-version = Créée avec la version { $version } de l'émulateur, différente de la vôtre. Elle risque de ne pas se charger.
save-states-other-rom = Créée avec un autre fichier de jeu. Elle risque de ne pas se charger.
notification-save-state = { $name } vous a envoyé une sauvegarde instantanée de { $title }

section-scans = Boîte et notice
scans-description = Ce que ScreenScraper propose pour { $title }. Ouvrez un scan pour le regarder ou l'utiliser comme visuel du jeu.
scans-unsupported = Les boîtes et notices viennent de ScreenScraper, pour les fichiers ROM des consoles qu'il couvre.
scans-not-configured = Le propriétaire du Depot n'a pas configuré ScreenScraper : les boîtes et notices sont désactivées.
scans-not-found = ScreenScraper ne connaît pas ce fichier de jeu
scans-none = ScreenScraper n'a ni boîte ni notice pour { $title }
scans-unavailable-quota_reached = Le Depot a utilisé ses requêtes ScreenScraper du jour.
scans-unavailable-closed = ScreenScraper ne répond pas pour le moment.
scans-unavailable-refused = ScreenScraper a refusé le compte du Depot. Demandez au propriétaire du Depot de le vérifier.
scans-image-missing = Ce scan n'est pas disponible
scans-item = { $kind } ({ $region })
scans-open-manual = Ouvrir la notice ({ $region })
manual-previous = Page précédente
manual-next = Page suivante
manual-page-of = Page { $page } sur { $count }
manual-page = Page { $page } du manuel
manual-page-error = Cette page n'a pas pu être affichée. Essayez une autre page, ou ouvrez le manuel hors de Patina.
manual-zoom-in = Agrandir
manual-zoom-out = Réduire
manual-open-outside = Ouvrir dans une autre application
manual-empty = Ce manuel n'a aucune page.
scans-use-cover = Utiliser comme jaquette
scans-use-logo = Utiliser comme logo
scans-kind-box_front = Face avant
scans-kind-box_back = Dos de la boîte
scans-kind-box_side = Tranche
scans-kind-box3d = Boîte en 3D
scans-kind-box_texture = Boîte dépliée
scans-kind-box_scan = Scan de la boîte
scans-kind-support_scan = Scan de la cartouche ou du disque
scans-kind-support_texture = Étiquette de la cartouche ou du disque
scans-kind-manual = Notice
scans-kind-wheel = Logo

section-ports = Portage natif
ports-available = Portage natif disponible
ports-description = Une version PC créée par un projet de décompilation. Elle utilise votre propre copie : elle lit la ROM que vous avez déjà, et Patina ne télécharge jamais de données du jeu pour elle.
ports-turned-off = L'installation des portages est désactivée.
ports-open-settings = Activez-la dans les réglages Émulateurs
ports-no-rom = Ajoutez la ROM du jeu à votre bibliothèque pour installer un portage.
ports-not-here = Le projet ne publie pas de version pour ce système.
ports-install = Installer
ports-update = Mettre à jour
ports-uninstall = Désinstaller
ports-installed = Version { $version }, installée le { $date }
ports-pick-rom = Au premier lancement, le portage demande votre ROM. Choisissez ce fichier :
ports-setting-heading = Portages natifs
ports-setting = Installer les portages natifs
ports-setting-help = Télécharge les portages depuis les versions GitHub officielles de leurs projets, vérifiées avec la somme de contrôle publiée par GitHub, et leur donne votre propre ROM. Jouer lance alors le portage ; revenez en arrière dans les versions du jeu.

settings-streaming = Streaming
sunshine-heading = Sunshine et Moonlight
sunshine-description = Ajoutez vos jeux installés à Sunshine sur ce PC, pour que Moonlight sur un Steam Deck, un téléphone ou une TV les affiche. Chacun se lance via Patina, donc le temps de jeu compte ici. Vos autres applications Sunshine restent inchangées.
sunshine-not-found = Sunshine n'est pas installé sur ce PC
sunshine-registered = { $count ->
    [one] Un jeu enregistré
   *[other] { $count } jeux enregistrés
}
sunshine-register = Enregistrer les jeux installés
sunshine-unregister = Retirer les jeux de Patina
sunshine-restart-hint = Enregistrez à nouveau après avoir installé des jeux. Si Moonlight n'affiche pas le changement, redémarrez Sunshine.

wake-heading = Allumer vos PC
wake-description = Allumez un autre de vos PC avant d'y streamer ou d'y installer un jeu. Le Depot envoie le signal de réveil : il doit être sur le réseau de ce PC, avec le Wake-on-LAN activé dans le Depot et dans le firmware du PC.
wake-empty = Aucun autre de vos PC ne s'est signalé au Depot
wake-action = Allumer
wake-unavailable = Le Wake-on-LAN est désactivé sur le Depot ou ce PC n'a pas signalé ses cartes réseau
wake-sent = Signal de réveil envoyé. Le PC peut mettre une minute à démarrer.

obs-heading = OBS
obs-description = Passez OBS sur une scène quand un jeu démarre et sur une autre quand il se termine. Activez le serveur WebSocket dans OBS, sous Outils, Paramètres du serveur WebSocket.
obs-enabled = Changer de scène avec les jeux
obs-address = Adresse WebSocket
obs-address-hint = En général ws://127.0.0.1:4455, ou l'adresse du PC de streaming.
obs-password = Mot de passe WebSocket
obs-password-hint = Conservé dans le trousseau du système.
obs-password-saved = Mot de passe enregistré
obs-password-remove = Supprimer le mot de passe
obs-load-scenes = Charger les scènes
obs-connected = { $count ->
    [one] Connecté : une scène
   *[other] Connecté : { $count } scènes
}
obs-scene-none = Ne pas changer de scène
obs-game-scene = Scène pendant le jeu
obs-idle-scene = Scène après le jeu
now-playing-file = Écrire le jeu en cours dans un fichier
now-playing-file-hint = Faites lire ce fichier à une source texte OBS, avec Lire depuis un fichier, pour afficher ce que vous jouez. Il est vide quand aucun jeu ne tourne.

downloads-space-heading = Espace après la file
downloads-space-after = { $queued } à écrire, { $free } libres ensuite
downloads-space-short = Il manque { $missing } : libérez de l'espace ou placez un téléchargement sur un autre disque

section-storage = Stockage
storage-not-movable = Cette copie n'est pas dans un dossier de bibliothèque Patina, Patina ne la déplace donc pas.
storage-no-other-folder = Ajoutez un autre dossier de bibliothèque, sur un autre disque, pour y déplacer des jeux.
storage-move-to = Déplacer vers
storage-folder-free = { $path } ({ $free } libres)
storage-move = Déplacer
storage-moving = Déplacement en cours. Vers un autre disque, chaque fichier est copié et vérifié avant de supprimer l'original.
storage-moved = Déplacé.
storage-suggestions-heading = Disques rapides et lents
storage-suggestions-description = Les jeux lancés ces deux dernières semaines tournent mieux depuis un SSD, et ceux délaissés depuis trois mois peuvent attendre sur un disque dur.
storage-suggestions-empty = Chaque jeu est sur le bon disque
storage-suggestions-empty-description = Les suggestions demandent des dossiers de bibliothèque sur un SSD et sur un disque dur.
storage-reason-played_lately = Joué récemment, sur un disque dur
storage-reason-not_played_lately = Pas joué depuis des mois, sur un SSD
storage-never-played = Jamais joué
storage-last-played = Joué { $when }
storage-to = Vers { $path }
storage-archive-in = Archiver dans
storage-archive-hint = Désinstalle le jeu dans un fichier compressé de ce dossier. La restauration ne demande aucun téléchargement.
storage-archive = Archiver
storage-archiving = Archivage en cours. L'archive est comparée au dossier du jeu avant sa suppression.
storage-archived = Archivé le { $date } : { $size } (le jeu occupe { $full }).
storage-restore = Restaurer
storage-restoring = Restauration et vérification des fichiers du jeu.
storage-delete-archive = Supprimer l'archive
storage-delete-archive-confirm = Sans son archive, le jeu devra être de nouveau téléchargé ou installé.
storage-copy-hint = Copiez le jeu sur une clé USB ou un partage réseau avec une somme de contrôle par fichier, pour l'installer sur un autre PC.
storage-copy-to-drive = Copier sur un disque
storage-copying = Copie et vérification de chaque fichier.
storage-copied = Copié dans { $path }.
drive-heading = Installer depuis un disque
drive-description = Choisissez un dossier de jeu que Patina a copié sur une clé USB ou un partage réseau. Chaque fichier est vérifié avant que le jeu rejoigne votre bibliothèque.
drive-choose = Choisir un dossier de jeu
drive-files = { $count ->
    [one] un fichier, { $size }
   *[other] { $count } fichiers, { $size }
}
drive-already-installed = Déjà installé
drive-install-in = Installer dans
drive-no-library-folder = Ajoutez d'abord un dossier de bibliothèque.
drive-installing = Copie et vérification de chaque fichier.
drive-installed = Installé. Le jeu est dans votre bibliothèque.
section-system = Affichage et alimentation
system-description = Appliqué au lancement du jeu et rétabli à sa fermeture.
system-unavailable = Cet ordinateur ne permet pas à Patina de changer l'affichage ou le profil d'alimentation. Sous Linux, il faut KDE Plasma pour l'affichage et power-profiles-daemon pour l'alimentation.
system-mode = Résolution et fréquence
system-mode-keep = Garder le mode actuel
system-mode-option = { $width } par { $height }, { $refresh } Hz
system-hdr = HDR
system-hdr-keep = Laisser le HDR tel quel
system-hdr-on = Activer le HDR
system-hdr-off = Désactiver le HDR
system-power = Profil d'alimentation performance
system-power-hint = Passe au profil performance pendant le jeu, puis revient au profil précédent.
system-power-limit = Limite de puissance
system-power-limit-hint = Règle la limite de puissance graphique (le TDP sur les consoles portables) pendant ce jeu, puis la remet.
system-power-limit-keep = La laisser telle quelle
system-fps-limit-hint = Par MangoHud, qui se charge alors dans ce jeu. Changez-la en jouant depuis le menu rapide.
overlay-save-state = Sauvegarder l'état
overlay-load-state = Charger l'état
overlay-state-saved = État sauvegardé.
overlay-state-loaded = État chargé.
overlay-performance-power = Profil d'alimentation performance
overlay-performance-power-hint = Jusqu'à la fin du jeu, puis retour au profil précédent.
overlay-fps-limit = Limite d'images par seconde
overlay-fps-limit-off = Sans limite
overlay-fps-limit-value = { $fps } i/s
overlay-hud = Affichage des performances
overlay-hud-default = Comme dans les paramètres
overlay-hud-hidden = Masqué
overlay-hud-fps-only = Images par seconde seulement
overlay-hud-compact = Barre compacte
overlay-hud-detailed = Détaillé
overlay-hud-full = Tout
overlay-power-limit = Limite de puissance
overlay-power-limit-hint = Actuellement { $watts } W. Plus bas économise la batterie et la chaleur, plus haut permet plus de vitesse.
overlay-power-limit-default = Comme avant le jeu
overlay-power-limit-value = { $watts } W
overlay-resolution-scale = Échelle de résolution
overlay-resolution-scale-hint = Appliquée au prochain lancement du jeu.
overlay-resolution-scale-default = Comme l'émulateur est réglé
overlay-resolution-scale-value = { $scale }x la résolution native
overlay-quit = Quitter le jeu
overlay-quit-confirm = Quitter maintenant
section-soundtrack = Bande originale
soundtrack-empty = Aucune bande originale trouvée. Patina cherche un dossier de bande originale dans le jeu, les bandes originales téléchargées par Steam et, pour un jeu du Depot, dans son dossier sur le Depot.
soundtrack-play = Lire
soundtrack-pause = Pause
soundtrack-previous = Piste précédente
soundtrack-next = Piste suivante
soundtrack-progress = Progression de la piste
soundtrack-cannot-play = Cette piste ne peut pas être lue ici. Essayez-en une autre.
section-speedrun = Chronomètre de speedrun
speedrun-settings = Chronomètre de speedrun
speedrun-hotkey = Raccourci démarrer ou découper
speedrun-hotkey-hint = Fonctionne pendant le jeu, pour le jeu dont le chronomètre est ouvert ou le jeu en cours. Laissez vide pour le désactiver.
speedrun-empty = Créez des segments pour ce jeu, ou importez un fichier de segments LiveSplit.
speedrun-category = Catégorie
speedrun-split-names = Segments
speedrun-split-names-hint = Un segment par ligne, dans l'ordre.
speedrun-create = Créer les segments
speedrun-import = Importer un fichier de segments
speedrun-splits-files = Fichiers de segments
speedrun-time = Chronomètre
speedrun-attempts = { $category }, { $count ->
    [one] une tentative
   *[other] { $count } tentatives
}
speedrun-start = Démarrer
speedrun-split = Découper
speedrun-pause = Pause
speedrun-resume = Reprendre
speedrun-undo = Annuler le segment
speedrun-skip = Passer le segment
speedrun-reset = Réinitialiser
speedrun-split-column = Segment
speedrun-delta-column = Écart au record
speedrun-best-column = Temps
speedrun-replace = Remplacer les segments
speedrun-game-time = Temps de jeu { $time }
autosplit-title = Auto-splitter
autosplit-hint = Un auto-splitter LiveSplit lance, coupe et remet à zéro le chrono pour vous pendant la partie. Il ne peut ni ouvrir de fichiers ni utiliser le réseau, et ne voit que les processus du jeu et ceux que vous autorisez.
autosplit-pick = Choisir un auto-splitter
autosplit-replace = Remplacer l'auto-splitter
autosplit-remove = Retirer l'auto-splitter
autosplit-files = Auto-splitters
autosplit-status-running = En marche
autosplit-status-stopped = Arrêté, relancez le jeu
autosplit-status-idle = Démarre avec le jeu
autosplit-asked = Processus demandés par l'auto-splitter
autosplit-asked-hint = L'auto-splitter veut lire ces programmes. N'en autorisez un que s'il fait partie du jeu, un émulateur par exemple.
autosplit-allow = Autoriser
autosplit-allowed = Programmes autorisés
autosplit-disallow = Ne plus autoriser
autosplit-file-setting = { $name } : ce réglage demande un fichier, qu'un auto-splitter ne peut pas ouvrir dans Patina.
editor-open = Modifier
editor-title = Modifier la capture
editor-tools = Outils de modification
editor-crop = Recadrer
editor-box = Cadre
editor-pen = Dessiner
editor-blur = Flouter
editor-undo = Annuler
editor-save = Enregistrer comme nouvelle image
editor-canvas = Capture en cours de modification
editor-not-ready = L'image n'est pas encore prête.
editor-hint-crop = Faites glisser sur la partie à garder.
editor-hint-box = Faites glisser pour encadrer une zone.
editor-hint-pen = Faites glisser pour dessiner.
editor-hint-blur = Faites glisser sur les noms, le chat ou tout ce qu'il faut masquer.
section-multiplayer = Multijoueur et série
play-modes = Façons de jouer ensemble
play-mode-solo = Un seul joueur.
play-badge-local_coop = Coop locale
play-badge-local_versus = Versus local
play-badge-split_screen = Écran partagé
play-badge-online_coop = Coop en ligne
play-badge-online = En ligne
play-badge-lan = Réseau local
play-badge-crossplay = Multiplateforme
play-local-players = { $count ->
    [one] { $count } joueur sur un PC
   *[other] Jusqu'à { $count } joueurs sur un PC
}
play-online-players = { $count ->
    [one] { $count } joueur en ligne
   *[other] Jusqu'à { $count } joueurs en ligne
}
game-series = Série
game-other-releases = Autres versions
related-remake = Remake
related-remaster = Remaster
related-port = Portage
related-owned = Dans votre bibliothèque
related-native-port = Portage natif
related-port-installed = Installé
library-series = Série : { $series }
filter-players-label = Jouer ensemble
filter-any-players = Toutes les façons de jouer
play-mode-local = Coop ou versus local
play-mode-split_screen = Écran partagé
play-mode-online = En ligne
play-mode-online_coop = Coop en ligne
play-mode-lan = Réseau local
game-night-title = Soirée jeux
game-night-on = La soirée jeux est lancée
game-night-description = Des amis jouent sur ce PC : aucune activité ni présence n'est enregistrée jusqu'à la fin, et le temps de jeu seulement pour les personnes placées ci-dessous.
game-night-seats-hint = Choisissez qui tient chaque manette. Les invités n'ont pas besoin de profil et leur partie n'est pas enregistrée.
game-night-controller = Manette { $number } : { $name }
game-night-guest = Invité
game-night-no-controllers = Branchez une manette pour choisir qui la tient.
game-night-start = Lancer la soirée jeux
game-night-end = Terminer la soirée jeux
game-night-row = Jeux à plusieurs
game-night-no-party-games = Aucun jeu installé n'indique encore se jouer à deux ou plus sur un PC.
section-prices = Historique des prix
prices-not-found = IsThereAnyDeal ne connaît pas ce jeu.
prices-unavailable = IsThereAnyDeal ne répond pas. Réessayez plus tard.
prices-best-now = Meilleur prix actuel
prices-at-shop = Chez { $shop }
prices-at-shop-cut = Chez { $shop }, { $cut } % de réduction
prices-lowest = Prix le plus bas
prices-lowest-detail = Chez { $shop } le { $date }
prices-no-changes = Aucun changement de prix ces deux dernières années.
prices-changes = Changements de prix récents
prices-date = Date
prices-shop = Boutique
prices-price = Prix
prices-cut = -{ $cut } %
prices-source = Prix fournis par IsThereAnyDeal
setting-price-country = Pays des prix
setting-price-country-help = Le code pays à deux lettres pour l'historique des prix, par exemple FR ou US. Votre Depot récupère les prix avec sa propre clé IsThereAnyDeal.
play-mode-local_four = Quatre ou plus sur un PC
play-mode-crossplay = Multiplateforme
series-installed = Installé
series-on-depot = Sur votre Depot
series-owned = Dans votre bibliothèque
series-count = { $count ->
    [one] { $count } jeu dans votre bibliothèque
   *[other] { $count } jeux dans votre bibliothèque
}
series-empty-title = Aucun jeu de cette série
series-empty-description = Aucun de vos jeux n'appartient à cette série pour l'instant. Ses détails ont pu changer après une mise à jour des métadonnées.
series-store-title = Ailleurs dans la série
series-store-source = D'après IGDB : les jeux de cette série qui ne sont pas dans votre bibliothèque.
series-store-open = Ouvrir sur IGDB
series-store-not-configured = Liez un Depot qui a des clés IGDB, ou ajoutez les vôtres dans Réglages, Métadonnées, pour voir le reste de la série.
series-store-unavailable = IGDB n'a pas répondu, seuls les jeux de votre bibliothèque s'affichent. Réessayez plus tard.
prices-chart = Meilleur prix au fil du temps, de { $low } à { $high }
prices-chart-caption = Meilleur prix toutes boutiques confondues. Pointez la courbe pour le détail.
prices-chart-point = { $date } : { $price } chez { $shop }

# Comptes (Accueil et Réglages, Métadonnées)
accounts-title = Vos comptes
accounts-home-hint = Facultatif. Connectez-les pour voir vos succès et tous les jeux que vous possédez.
accounts-hide = Masquer
accounts-ready = Connecté
accounts-signed-in-as = Connecté en tant que { $name }
accounts-add-key = Ajouter une clé
accounts-depot-hint = Liez un Depot qui a les clés, et vous n'avez besoin d'aucune.
accounts-depot-no-keys = Lié. Son propriétaire n'a encore ajouté aucune clé de service.
accounts-depot-services = Fait les recherches pour vous sur { $services }.
accounts-steam-sign-in = Se connecter avec Steam
accounts-steam-hint = Vos succès et les jeux que vous possédez. Vous vous connectez sur la page de Steam ; Patina ne voit jamais votre mot de passe.
accounts-steam-waiting = Terminez la connexion dans votre navigateur.
accounts-steam-app = Utilise le compte de l'application Steam de cet ordinateur.
accounts-steam-needs-key = Votre compte est connu. Le lire demande une clé Steam, sur votre Depot ou la vôtre.
accounts-retro-hint = Les succès des jeux rétro. Avec une clé sur votre Depot, votre nom d'utilisateur suffit.
accounts-retro-needs-key = { $name } est enregistré. Vos succès s'affichent dès que le propriétaire du Depot ajoute une clé RetroAchievements.
metadata-keys-title = Clés de service
metadata-keys-help = Les clés de votre Depot lié sont utilisées en premier. Les vôtres complètent le reste.
metadata-key-depot = Depuis votre Depot
metadata-use-own-key = Ajouter ma propre clé

## Options pour développeurs

settings-developer = Développeur
developer-unlock-hint = { $count ->
    [one] Appuyez encore une fois pour débloquer les options pour développeurs.
   *[other] Appuyez encore { $count } fois pour débloquer les options pour développeurs.
}
developer-open = Ouvrir les options pour développeurs
developer-show = Afficher les options pour développeurs
developer-show-help = Désactivez pour masquer cette page. Appuyez cinq fois sur le logo dans À propos pour la retrouver.
developer-replay = Rejouer
settings-replay-onboarding = Rejouer la prise en main
settings-replay-onboarding-help = Rouvre la configuration du premier lancement. Votre bibliothèque et vos réglages restent.
developer-replay-launch = Lire la scène d'ouverture
developer-replay-launch-help = La scène que Patina montre au démarrage.
developer-replay-launch-reduced = Désactivez la réduction des animations pour la lire.
developer-replay-update = Afficher la fenêtre de mise à jour
developer-replay-update-help = Une démonstration : rien n'est téléchargé ni installé.
developer-replay-update-title = Démonstration de mise à jour
controller-test-title = Manette
controller-test-help = Voyez quels boutons et sticks Patina reçoit.
controller-test-start = Tester la manette
controller-test-none = Aucune manette trouvée. Branchez-en une et appuyez sur un bouton.
controller-test-stop-help = Maintenez le bouton de droite une seconde pour arrêter.
controller-test-sticks = Sticks : { $values }
controller-test-left-stick = Stick gauche
controller-test-right-stick = Stick droit
controller-test-up = Haut
controller-test-down = Bas
controller-test-left = Gauche
controller-test-right = Droite
controller-test-home = Accueil
test-title = À tester
test-help = Les nouveautés qui demandent une vraie personne, une manette ou un compte. Dites ce qui marche, puis copiez le rapport pour le partager.
test-works = Marche
test-broken = Cassé
test-not-tested = Pas testé
test-progress = { $done } sur { $total } testés
test-copy = Copier le rapport
test-copied = Rapport copié.
test-top-bar = Barre du haut de Big Picture
test-top-bar-how = Parcourez-la avec une manette. Rien ne bloque, ne se chevauche ou n'est trop petit sur votre écran.
test-search-controller = Rechercher avec une manette
test-search-controller-how = Dans Big Picture, ouvrez la recherche, tapez un jeu, fermez le clavier, puis choisissez un résultat.
test-search-mouse = Rechercher avec une souris
test-search-mouse-how = Dans Big Picture, cliquez sur la recherche, tapez au clavier, puis cliquez sur un résultat.
test-controller-buttons = Boutons d'épaule, gâchettes et raccourcis
test-controller-buttons-how = Dans Big Picture, les boutons d'épaule changent d'onglet, les gâchettes passent de rangée en rangée, et les aides en bas sont justes.
test-cursor-rest = Curseur au repos
test-cursor-rest-how = Dans Big Picture, ne touchez à rien pendant plus d'une minute. Le curseur s'arrête, puis repart à votre prochain appui.
test-sharp-pictures = Images plus nettes
test-sharp-pictures-how = Les jaquettes, fonds et icônes sont nets sur votre écran, et les déplacements restent fluides.
test-app-update = Mettre Patina à jour
test-app-update-how = Acceptez une mise à jour. La barre avance, et Patina se rouvre tout seul dans la nouvelle version.
test-steam-sign-in = Se connecter avec Steam
test-steam-sign-in-how = Dans Paramètres, Métadonnées, connectez-vous sur la page de Steam. Votre compte apparaît ensuite dans Patina.
test-depot-link = Lier un Depot
test-depot-link-how = Ouvrez un lien créé dans la page d'administration du Depot. Patina demande confirmation, puis montre les jeux du Depot.
test-move-game = Déplacer un jeu sur un autre disque
test-move-game-how = Après le déplacement, le jeu démarre et garde sa jaquette et son fond.
test-windows-install = Installer et mettre à jour sous Windows
test-windows-install-how = Installez Patina avec l'installateur, puis acceptez une mise à jour. Votre bibliothèque reste.

nav-feed = Fil
nav-my-profile = Mon profil
feed-title = Nouveau sur le Depot
feed-description = Chaque jeu ajouté au Depot, du plus récent au plus ancien.
feed-added = Ajouté { $when }
feed-everyone = Tout le monde sur le Depot
feed-everyone-empty = Personne d'autre n'est encore sur ce Depot. Son propriétaire ajoute des personnes et leur envoie un lien.
feed-is-friend = En ami
friends-group-playing = En jeu
friends-group-online = En ligne
friends-group-offline = Hors ligne
friends-find = Voir tout le monde sur le Depot
friends-search = Rechercher dans les amis
friends-search-none = Personne ne porte ce nom parmi vos amis.
friends-see-profile = Voir votre profil
friends-edit-status = Modifier le statut
person-add-picture = Ajouter une image
person-change-picture = Changer l'image
person-remove-picture = Retirer l'image
person-picture-unreadable = Patina ne peut pas lire cette image. Essayez un PNG ou un JPEG.
person-retro-points = { $name } a { $points } points.
person-retro-none = Aucun succès ces 30 derniers jours.
person-retro-unlock-points = { $points } points
tools-title = Outils
tools-description = Depuis votre Depot. Patina les enregistre dans votre dossier Téléchargements et ne les ouvre jamais.
tools-open-folder = Afficher dans le dossier
test-profile-picture = Image de profil
test-profile-picture-how = Ouvrez votre profil depuis le menu à votre nom et ajoutez une image. Elle s'affiche dans Amis, Discussion et Fil, et chez les autres personnes du Depot.
test-retro-username = Nom RetroAchievements
test-retro-username-how = Enregistrez votre nom d'utilisateur dans Paramètres, Métadonnées. Avec une clé sur le Depot, votre profil montre vos points et vos derniers succès.
test-depot-tools = Outils du Depot
test-depot-tools-how = Mettez un fichier dans le dossier d'outils du Depot. Il s'affiche en bas de Téléchargements et s'enregistre dans votre dossier Téléchargements.
action-copy-text = Copier le texte
recap-copy-failed = Impossible de copier le texte.
feed-no-game = Aucun jeu
tools-download = Télécharger

# Store browse and search
search-in-library = Dans votre bibliothèque
search-in-store = Dans la boutique
search-library-none = Aucun jeu de votre bibliothèque ne correspond à « { $query } »
search-library-all = Voir les { $count } dans la bibliothèque
search-library-count = { $count ->
    [one] Voir { $count } résultat dans votre bibliothèque
   *[other] Voir { $count } résultats dans votre bibliothèque
}
search-library-failed = La recherche dans votre bibliothèque a échoué.
search-title = Résultats pour « { $query } »
search-store-none = Aucun jeu de la boutique ne correspond à « { $query } »
search-start-title = Rechercher dans votre bibliothèque et la boutique
search-start-help = Tapez un nom dans le champ de recherche en haut. Vos jeux viennent d'abord, puis toute la boutique, avec des filtres de prix, de genre et plus encore.
search-start-browse = Ou parcourez la boutique
browse-list-top_sellers = Meilleures ventes
browse-list-top_sellers-help = Ce qui se vend le mieux dans la boutique en ce moment.
browse-list-most_played = Les plus joués
browse-list-most_played-help = Les jeux avec le plus de joueurs en ce moment.
browse-list-deals = Promotions
browse-list-deals-help = Tous les jeux dont le prix est réduit en ce moment.
browse-list-new_releases = Nouveautés
browse-list-new_releases-help = Les derniers jeux, du plus récent au plus ancien.
browse-list-popular_new = Nouveautés populaires
browse-list-popular_new-help = Des jeux récents auxquels beaucoup jouent déjà.
browse-list-upcoming = À venir
browse-list-upcoming-help = Les jeux qui ne sont pas encore sortis.
browse-list-top_rated = Les mieux notés
browse-list-top_rated-help = Les jeux que les joueurs évaluent le mieux.
browse-list-free = Jeux gratuits
browse-list-free-help = Les jeux qui ne coûtent rien.
browse-all-games = Tous les jeux
browse-all-games-help = Les jeux de la boutique que vous n'avez pas encore.
browse-unknown-tag = Étiquette { $id }
browse-event-live = En cours, du { $from } au { $to }
browse-event-dates = Du { $from } au { $to }
browse-event-over = Cet événement est terminé
browse-event-over-help = La boutique ne l'affiche plus. Ces jeux correspondent à son thème.
browse-total = { $count ->
    [one] { $count } jeu
   *[other] { $count } jeux
}
browse-filters = Filtres
browse-filters-active = Filtres ({ $count })
browse-active-filters = Filtres utilisés
browse-remove-filter = Retirer le filtre : { $filter }
browse-clear-all = Tout effacer
browse-look-comfortable = Grandes jaquettes
browse-look-dense = Petites jaquettes
browse-look-list = Liste
row-previous = Voir les précédents
row-next = Voir les suivants
browse-sort-relevance = Pertinence
browse-sort-released = Date de sortie
browse-sort-reviews = Évaluations
browse-sort-price_low = Prix croissant
browse-sort-price_high = Prix décroissant
browse-sort-discount = Plus forte réduction
browse-sort-name = Nom
browse-price = Prix
browse-up-to-price = Jusqu'à { $price }
browse-on-sale = En promotion
browse-discount = Réduction minimale
browse-discount-step = { $percent } %
browse-discount-chip = Au moins { $percent } % de réduction
browse-tags = Genres et étiquettes
browse-tags-search = Rechercher un genre
browse-tags-none = Aucun genre ni étiquette ne correspond à « { $text } »
browse-positive = Minimum d'évaluations positives
browse-positive-step = { $percent } %
browse-positive-chip = Au moins { $percent } % d'avis positifs
browse-show-only = Préférences
browse-deck = Steam Deck
browse-deck-help = Vérifié ou jouable dessus
browse-controller = Compatible manette
browse-hide-owned = Masquer les jeux possédés
browse-hide-ai = Masquer les jeux avec du contenu IA
browse-ownership-all = Avec les jeux possédés
browse-ownership-owned = Jeux possédés seulement
browse-ownership-not_owned = Jeux possédés masqués
browse-players = Façons de jouer
browse-years = Année de sortie
browse-years-this = Cette année
browse-years-from = Depuis { $from }
browse-years-to = Jusqu'en { $to }
browse-years-between = { $from } à { $to }
browse-stale = La boutique est injoignable. Ces jeux viennent d'une visite précédente.
browse-end = Vous les avez tous vus
browse-few-left = Peu de jeux correspondent, et beaucoup de pages n'en avaient aucun.
browse-look-on = Continuer à chercher
browse-empty-help = Retirez un filtre pour voir plus de jeux.
# End of store browse and search

# Discover hub
store-categories = Catégories de la boutique
store-category-for-you = Pour vous
store-category-top_sellers = Top ventes
store-category-deals = Promos
store-category-popular_new = Nouveautés
store-category-upcoming = À venir
store-category-most_played = Plus joués
store-category-top_rated = Mieux notés
store-category-free = Gratuits
store-category-events = Festivals et soldes
store-category-genres = Genres
store-category-wishlist = Liste de souhaits
store-category-calendar = Calendrier
store-category-taste = Vos goûts
store-genres-title = Genres et étiquettes
store-genres-search = Rechercher un genre ou une étiquette
store-genres-none = Aucun genre ni étiquette ne correspond à « { $text } »
store-genres-heading = Genres
store-tags-heading = Étiquettes populaires
store-tags-matching = Étiquettes
store-event-live-sale = Soldes en cours
store-event-live-fest = Festival en cours
store-event-live-next_fest = Démos en cours
store-event-open = Voir les jeux
store-event-ends = Se termine le { $date }, { $when }
store-event-starts = Commence le { $date }, { $when }
store-events-next = Soldes et festivals
store-events-announced = Annoncés
store-events-empty-title = Aucun festival ni solde annoncé
store-events-empty-description = Les soldes et festivals apparaissent ici dès que la boutique les annonce.
discover-see-all-of = Tout voir : { $title }
discover-deals = Promotions à saisir
discover-genres = Parcourir par genre
discover-browse-all = Parcourir avec des filtres
discover-more-to-explore = Encore plus à découvrir
discover-new-ready = De nouveaux jeux sont prêts
discover-updated = Mis à jour { $when }
discover-refresh-failed = La boutique n'a pas pu être actualisée. Réessayez plus tard.
discover-row-popular_new = Nouveautés populaires
discover-row-most_played = Les plus joués en ce moment
discover-row-top_rated = Les mieux notés
discover-row-free_to_play = Jeux gratuits
discover-row-under_price = À moins de { $subject }
discover-row-hidden_gems = Pépites méconnues
test-discover-hub = Découvrir à la manette
test-discover-hub-how = Dans Big Picture, ouvrez Découvrir. Parcourez au stick la barre de catégories, les jeux mis en avant, quelques rangées et la liste sans fin. Appuyez sur X tout en bas : le focus revient à la barre de catégories. Ouvrez Genres et choisissez-en un.
test-discover-new-games = Nouveaux jeux dans Découvrir
test-discover-new-games-how = Laissez Découvrir ouvert plus d'une demi-heure. Rien ne bouge tout seul. Quand la boutique a changé, un bouton De nouveaux jeux sont prêts apparaît, et il affiche ces jeux.
test-store-browse = Parcourir la boutique à la manette
test-store-browse-how = Ouvrez Promos dans Découvrir, faites défiler quelques minutes, réglez des filtres, ouvrez un jeu et appuyez sur B. Vous devez revenir sur le même jeu.
test-store-search = Rechercher dans la boutique
test-store-search-how = Tapez une partie d'un titre, puis appuyez sur Entrée, aussi depuis le clavier à l'écran. La page de recherche doit s'ouvrir avec vos jeux d'abord. Réglez ensuite des années de sortie que peu de jeux respectent : la recherche continue avec le bouton, et le focus y reste.
test-store-age-limit = Limites d'âge dans Découvrir
test-store-age-limit-how = Donnez une limite d'âge à un profil et passez sur ce profil. Découvrir et les listes de la boutique ne doivent montrer que des jeux permis, aussi une minute plus tard, quand d'autres jeux ont été classés.
# End of Discover hub

launch-status-label = Démarrage de { $title }
launch-status-seconds = { $seconds } s
launch-status-slow = Cela peut prendre une minute, surtout la première fois.
launch-step-checking_saves = Recherche de sauvegardes plus récentes.
launch-step-preparing = Préparation du jeu.
launch-step-setting_up_windows = Premier démarrage : installation de ce qu'il faut aux jeux Windows.
launch-step-waiting_for_store = En attente de l'application de la boutique, qui doit démarrer le jeu.
launch-step-preparing_shaders = Steam prépare les shaders du jeu.
launch-step-waiting_for_window = Le jeu tourne. En attente de sa fenêtre.
test-launch-status = Voir ce qu'attend un jeu qui démarre
test-launch-status-how = Lancez un jeu Windows. Une barre indique ce qu'il attend, puis disparaît quand la fenêtre du jeu s'ouvre.

## Games the Depot still checks
pending-games = { $count ->
    [one] 1 jeu est en cours de vérification sur votre Depot. Il rejoindra votre bibliothèque tout seul.
   *[other] { $count } jeux sont en cours de vérification sur votre Depot. Ils rejoindront votre bibliothèque tout seuls.
}
pending-game = En cours de vérification, { $percent } %
action-show-list = Afficher la liste
action-hide-list = Masquer la liste
test-pending-games = Jeux en cours de vérification
test-pending-games-how = Ajoutez un gros jeu à votre Depot. La bibliothèque doit indiquer qu'il est en cours de vérification, avec un pourcentage, puis afficher le jeu toute seule dans la minute qui suit la fin.
test-parallel-downloads = Téléchargements plus rapides
test-parallel-downloads-how = Téléchargez un jeu composé de nombreux petits fichiers, comme Hearts of Iron IV, depuis un Depot en version 0.1.9 ou plus récente. Cela doit prendre des minutes, pas des heures. Mettez en pause, reprenez, puis vérifiez que le téléchargement repart d'où il en était et que le jeu se lance. Lancez ensuite un autre téléchargement, annulez-le et videz la liste aussitôt : aucun fichier ne doit rester dans le dossier .patina-downloads de votre bibliothèque.
test-switch-updates = Mises à jour et DLC Switch
test-switch-updates-how = Installez un jeu Switch qui a une mise à jour et des DLC sur votre Depot, puis jouez-y avec Ryubing, et avec Eden si vous l'avez. La version affichée dans le jeu doit être la plus récente, et les DLC doivent être là.
