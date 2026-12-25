---
title: "Menus"
description: "Les cinq menus de la barre, ce que fait chaque entrée et où elle s'applique."
sidebar:
  order: 0
---

La barre de menus a les mêmes cinq menus dans tous les modes : **Fichier**, **Édition**, **Affichage**, **Outils** et **Aide**. Une entrée inutile dans le mode affiché est masquée ; une entrée qu'on ne peut pas utiliser pour l'instant est grisée. Sur l'écran de démarrage, avant d'ouvrir un document, seuls ce qui ouvre un document, les réglages et l'aide sont actifs.

:::note
Cette page est écrite d'après le code de l'application. Vérifiez une entrée dans l'application si elle compte pour vous ; les raccourcis clavier sont avec Cmd sur Mac et Ctrl ailleurs.
:::

## Fichier

| Entrée | Raccourci | Modes | Ce qu'elle fait |
|---|---|---|---|
| **Ouvrir…** | Cmd+O | tous | Ouvre un modèle (`.ldr`, `.mpd`, `.dat`) ou une archive `.tsra` |
| **Nouvelle pièce** | | tous | L'éditeur de pièce sur une pièce vide (application de bureau seulement) |
| **Ouvrir récent** | | tous | Les derniers modèles ouverts (application de bureau seulement) |
| **Fermer** | Cmd+W | tous | Quitte le document et revient à l'écran de démarrage (application de bureau seulement) |
| **Enregistrer** | Cmd+S | tous | Voir [Enregistrer, exporter et comparer](/tessera-studio/fr/reference/save-export-compare/) |
| **Enregistrer sous…** | Maj+Cmd+S | tous | Même page : les parties de l'archive à inclure |
| **Propriétés…** | | tous | L'auteur, la description, la licence et les mots-clés de la composition, gardés dans l'archive |
| **Ouvrir une scène…** | | Viewer | Lit un fichier de scène (décor, caméras, animation) |
| **Importer des éléments…** | | Viewer | Reprend une animation, des caméras ou un décor d'un autre fichier |
| **Importer une liste de pièces (stock)…** | | Éditeur de modèle | Les pièces avec lesquelles construire, depuis un CSV |
| **Exporter** | | Viewer | Images et vidéo, animation, caméras, décor, modèle LDraw (application de bureau seulement) |
| **Comparer** | | Éditeur de modèle, Viewer | Avec un fichier, ou avec la bibliothèque officielle |
| **Exporter la notice…** | Cmd+E | Notice | Le PDF et les images de la notice |

## Édition

| Entrée | Raccourci | Modes | Ce qu'elle fait |
|---|---|---|---|
| **Annuler, Rétablir** | Cmd+Z, Maj+Cmd+Z | Éditeur de modèle | Recule et avance dans l'historique |
| **Pivoter** | R | Éditeur de modèle | Tourne la sélection |
| **Dupliquer** | Cmd+D | Éditeur de modèle | Copie la sélection |
| **Supprimer** | Suppr | Éditeur de modèle | Retire la sélection |
| **Placement** | | Éditeur de modèle | Recentrer le modèle sur 0/0/0, redresser à l'origine, poser au sol, mettre l'origine du groupe ici, nettoyer les coordonnées |
| **Prendre la référence** | K | Éditeur de modèle | Prend la pièce sous le curseur comme référence pour les suivantes |
| **Réglages…** | Cmd+, | tous | La fenêtre des préférences : bibliothèque LDraw, langue, dossiers |

## Affichage

| Entrée | Raccourci | Modes | Ce qu'elle fait |
|---|---|---|---|
| **Cadrer** | F | tous | Cadre le modèle dans la vue |
| **Gizmos** | G | Viewer | Montre ou cache les poignées des lumières, caméras et points |
| **Axes** | | Éditeur de modèle | Montre ou cache les axes |
| **Panneaux** | | Viewer, Éditeur de modèle, Éditeur de pièce | Ouvre ou ferme un panneau ancré |
| **Disposition** | | tous | La disposition par défaut, garder l'actuelle comme défaut, et des profils nommés à enregistrer, appliquer et supprimer |
| **Performances…** | | tous | La fenêtre du débit d'images et de la mémoire |

## Outils

Dans le Viewer, le menu ouvre les panneaux **Caméras de prise de vue** et **Timeline**. Dans l'éditeur de pièce, il contient les outils de la pièce : le générateur de primitives, le générateur d'arêtes, les outils de réparation (rectifier, unrectifier, fusion, unificator, jonctions en T, accorder les faces), l'origine, les coupes (diviser les quads, diviser les arêtes), les formes (extruder, coque, arrondir, symétriser), le mode lecture seule et le débogueur. Ils sont décrits dans [l'éditeur de pièce](/tessera-studio/fr/part-editor/drawing/).

## Aide

| Entrée | Raccourci | Ce qu'elle fait |
|---|---|---|
| **Tutoriel…** | | Les tutoriels guidés, avec un modèle à construire |
| **Raccourcis clavier** | | La liste pour le mode affiché |
| **Serveur MCP…** | | Laisse un assistant piloter le Studio : voir [Pilotage par MCP](/tessera-studio/fr/reference/mcp/) |
| **Journaux…** | | Les derniers messages du programme |
| **Signaler un problème…** | Alt+Cmd+B | Prépare un rapport avec les dernières actions, à envoyer |
| **À propos de Tessera** | | La version, les licences et les crédits |
