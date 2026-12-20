## Navigation and shell

nav-label = Navigation principale
nav-home = Accueil
nav-library = Bibliothèque
nav-downloads = Téléchargements
nav-settings = Paramètres
search-label = Rechercher dans la bibliothèque
search-placeholder = Rechercher dans la bibliothèque
search-see-all = { $count ->
    [one] Voir le résultat pour « { $query } »
   *[other] Voir les { $count } résultats pour « { $query } »
}
search-results = Résultats de recherche
search-no-results = Aucun jeu ne correspond à « { $query } »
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
about-version = Patina { $version }
about-licence = Patina est un logiciel libre sous licence GNU GPL 3.0.

## Onboarding

onboarding-welcome-title = Bienvenue dans Patina
onboarding-welcome-body = Une seule bibliothèque pour vos jeux PC et console. Patina commence par ce qui est déjà installé sur cet ordinateur.
action-get-started = Commencer
onboarding-stores-title = Trouvé sur cet ordinateur
onboarding-stores-empty = Aucune boutique trouvée. Vous pouvez quand même ajouter des jeux depuis un dossier de bibliothèque.
onboarding-folder-title = Choisir un dossier de bibliothèque
onboarding-folder-body = Les jeux que vous ajoutez ou téléchargez arrivent ici, rangés par plateforme. Choisissez un disque avec de la place.
onboarding-folder-none = Aucun dossier choisi
onboarding-importing = Importation
action-choose-folder = Choisir un autre dossier
action-skip-folder = Passer pour l'instant
action-finish-setup = Ouvrir ma bibliothèque
drive-free = { $free } libres sur { $total }

## Errors

error-screen = Cet écran n'a pas pu s'afficher. Rechargez Patina pour réessayer.
action-reload = Recharger
error-title = Un problème est survenu
error-not_found = Cet élément n'existe plus.
error-invalid_input = Certaines valeurs ne sont pas valides. Vérifiez-les et réessayez.
error-already_running = Ce jeu est déjà lancé.
error-not_installed = Installez ce jeu pour y jouer.
error-launch_failed = Le jeu n'a pas pu démarrer. Vérifiez ses options de lancement.
error-runner_missing = Installez Proton ou Wine dans les paramètres pour lancer les jeux Windows.
error-emulator_missing = Configurez d'abord un émulateur pour cette plateforme.
error-network = Patina n'a pas pu accéder au réseau. Vérifiez votre connexion et réessayez.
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
