---
title: "FAQ et dépannage"
description: "Les problèmes courants et leurs solutions."
sidebar:
  order: 7
---

## Le modèle est vide ou des pièces manquent

La bibliothèque LDraw est introuvable ou trop ancienne. Ouvrez **Édition > Réglages…** : le bloc *Bibliothèque LDraw* dit si le dossier est valide, et propose de la mettre à jour ou de la réinstaller. Voir [La bibliothèque LDraw](/tessera-studio/fr/getting-started/ldraw-library/). Une pièce trop récente pour votre version apparaît aussi comme manquante : mettez la bibliothèque à jour.

## La fenêtre reste noire sur le web

Le Studio web demande WebGPU. Si le navigateur n'en a pas (un Safari ancien, par exemple), ajoutez `?backend=gl` à l'adresse pour utiliser le repli WebGL. Voir [Studio web](/tessera-studio/fr/reference/web-studio/).

## La démo en ligne n'est pas disponible

Elle est coupée pour l'instant. Construisez-la vous-même : `make web && make serve-web`, ou utilisez l'application de bureau.

## L'export MP4 est grisé ou échoue

Le MP4 demande `ffmpeg`. Regardez le bloc *Vidéo (ffmpeg)* des [Réglages](/tessera-studio/fr/reference/preferences/) ; les images et suites d'images fonctionnent sans lui.

## Les raccourcis clavier ne font rien dans le navigateur

Sur Mac ils utilisent <kbd>Cmd</kbd> (<kbd>Ctrl</kbd> ailleurs). Cliquez d'abord la vue 3D ou le panneau pour que la page ait le focus. La liste complète est sous **Aide > Raccourcis clavier**.

## Enregistrer ne réécrit pas mon fichier dans le navigateur

Un navigateur ne peut pas réécrire un fichier : **Enregistrer** télécharge le document en archive `.tsra`. Voir [Enregistrer, exporter et comparer](/tessera-studio/fr/reference/save-export-compare/).

## J'ai fermé le programme sans enregistrer

Sur le bureau, une copie de récupération vous attend. Voir [Récupérer le travail non enregistré](/tessera-studio/fr/reference/recovery/).

## Une couleur est signalée comme non officielle

Les données Rebrickable disent que la pièce n'a jamais été produite dans cette couleur. Téléchargez-les dans les [Réglages](/tessera-studio/fr/reference/preferences/) et utilisez l'onglet **Officielles** du panneau Couleur.

## L'auteur du modèle manque dans la notice

Il vient de l'en-tête du modèle (la ligne `Author:`). Ajoutez-le dans l'éditeur de modèle, **Fichier**.

## Signaler un problème

**Aide > Signaler un problème…** (Alt+Cmd+B) prépare un rapport avec les dernières actions et les journaux, que vous pouvez relire avant de l'envoyer. **Aide > Journaux…** montre les derniers messages du programme.
