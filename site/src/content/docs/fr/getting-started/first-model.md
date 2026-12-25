---
title: "Premier modèle"
description: "Ouvrir un modèle, changer de mode, enregistrer."
sidebar:
  order: 4
---

## Ouvrir un modèle

- **Depuis le Finder** (macOS) : double-cliquer un fichier `.tsra`, `.mpd` ou `.ldr`.
- **Depuis l'écran d'accueil** ou la barre du haut : **Ouvrir…**.
- **Depuis un terminal** : `tessera-studio studio voiture.mpd --mode viewer` (voir la [ligne de commande](/tessera-studio/fr/reference/command-line/)).

L'écran d'accueil propose **Nouveau modèle vide**, **Ouvrir…**, **Nouvelle pièce** et les fichiers **Récents**. Un fichier `.dat` est une pièce : il ouvre directement l'[éditeur de pièce](/tessera-studio/fr/part-editor/drawing/).

La première fois, la [bibliothèque LDraw](/tessera-studio/fr/getting-started/ldraw-library/) est nécessaire : une fenêtre propose de la télécharger.

## Changer de mode

Une fenêtre, quatre modes, choisis dans la barre du haut :

| Mode | Pour |
|---|---|
| **Viewer** | regarder le modèle : décor, lumières, caméras, timeline, animation de montage |
| **Éditer** | construire le modèle |
| **Notice** | mettre en page la notice de montage |
| **Pièce** | éditer une pièce `.dat` (ouvert par un fichier `.dat`) |

Les raccourcis de chaque mode sont dans la [référence](/tessera-studio/fr/reference/shortcuts/).

## Enregistrer

- **Ctrl / Cmd + S** enregistre le modèle, ou la scène dans le Viewer, ou l'archive `.tsra` ouverte (**Enregistrer** dans la barre du haut).
- Un fichier est écrit à côté de sa destination, puis renommé par-dessus l'ancien : un enregistrement qui échoue laisse la version précédente intacte (voir [fichiers](/tessera-studio/fr/reference/files/)).
- Si le Studio est fermé avec des modifications non enregistrées, il peut proposer de les récupérer au lancement suivant.
