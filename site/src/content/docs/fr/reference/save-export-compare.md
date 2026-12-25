---
title: "Enregistrer, exporter et comparer"
description: "Ce que fait Enregistrer dans chaque mode, les parties d'une archive, les exports, et la comparaison d'un fichier avec un autre ou avec la bibliothèque officielle."
sidebar:
  order: 0.5
---

:::note
Cette page est écrite d'après le code de l'application. Les entrées de menu sont listées sur la page [Menus](/tessera-studio/fr/reference/menus/).
:::

## Enregistrer

Ce qu'**Enregistrer** (Cmd+S) écrit dépend du mode et de l'origine du document.

| Mode | Enregistrer écrit |
|---|---|
| **Viewer** | Dans l'archive `.tsra` d'où vient la composition ; sinon, dans le fichier de scène ouvert ou enregistré en dernier ; sinon, il demande comme **Enregistrer sous** |
| **Éditeur de modèle** | Le modèle (`.ldr`, `.mpd`, `.dat`), et dans son archive `.tsra` s'il a été ouvert depuis une archive. La liste de pièces gardée à côté du modèle est enregistrée avec |
| **Notice** | Les réglages de la notice, à côté du modèle (`<nom>.notice.json`), et dans l'archive s'il y en a une |

Les fichiers sont écrits à côté de leur destination, puis renommés par-dessus l'ancien : un enregistrement qui échoue laisse la version précédente intacte.

### Dans le navigateur

Le Studio web n'a pas de fichier à réécrire : **Enregistrer** propose donc un téléchargement. C'est le document entier, en archive `.tsra` : le modèle tel qu'il est, et ce sur quoi le mode travaille (la composition dans le Viewer, la notice dans la Notice). Si vous avez ouvert une archive, ses autres parties restent dans ce que vous téléchargez. La scène seule reste disponible par **Enregistrer la scène** (un `scene.json`).

## Enregistrer sous : les parties d'une archive

**Enregistrer sous…** écrit une archive `.tsra` et laisse choisir ce qu'elle contient :

| Partie | Contenu |
|---|---|
| **Le modèle** | Le fichier `.mpd`. Sans lui, l'archive s'ouvre sur un modèle déjà présent |
| **Le décor** | Ciel, sol, lumières et images des fonds |
| **Les caméras de prise de vue** | Les caméras et la taille de sortie |
| **L'animation** | Clés, coupes et assemblage |
| **Les réglages de la notice** | Ce que le mode Notice a enregistré |

Une partie indisponible est grisée avec la raison (par exemple, le modèle n'est pas un fichier sur le disque). Écrire par-dessus une archive qui contient une partie que vous avez écartée la fait perdre : l'application liste ces parties avant d'écrire.

## Propriétés

**Fichier > Propriétés…** est l'identité de la composition, gardée dans le manifeste de l'archive : l'auteur de la composition, une description, la licence, des mots-clés et un lien. **Auteur de l'animation** est crédité dans les vidéos. La fenêtre liste aussi ce que le document contient (modèle, caméras, animation avec sa durée et son nombre de pistes, décor). L'auteur du modèle lui-même est dans son en-tête (Éditeur de modèle, **Fichier**).

## Exporter

Le sous-menu **Fichier > Exporter** est dans le Viewer et dans l'application de bureau.

| Entrée | Écrit |
|---|---|
| **Images et vidéo…** | Des images PNG des caméras de prise de vue, ou l'animation en vidéo (MP4, avec FFmpeg installé) |
| **Animation** | `animation.json` |
| **Caméras** | `cameras.json` |
| **Décor** | `stage.json` |
| **Modèle LDraw (pour soumission)** | Le modèle en `.mpd` ou `.ldr` (un `.ldr` ne contient qu'une section : un modèle qui en a plusieurs est exporté en `.mpd`) |

**Importer des éléments…** (Viewer) relit ces mêmes fichiers, d'une autre composition. La notice a son propre export, **Exporter la notice…** (Cmd+E), décrit dans [Export](/tessera-studio/fr/instructions/export/).

## Comparer

**Fichier > Comparer** relit le fichier ouvert face à un autre. Il ouvre un écran de relecture avec la référence et la proposition.

- **Avec un fichier…** : vous choisissez le fichier à comparer.
- **Avec la bibliothèque officielle** : pour une pièce, la compare à la pièce du même nom dans la bibliothèque LDraw. Pour un modèle, ce n'est pas encore disponible, et l'application le dit.

On compare deux pièces (`.dat`) ou deux modèles, pas l'un avec l'autre. Dans la relecture :

| Commande | Effet |
|---|---|
| **Côte à côte** | Les deux vues l'une à côté de l'autre (gauche et droite, ou haut et bas) |
| **Fondu** | Une vue se fond dans l'autre |
| **Balayage** | Une ligne de séparation à faire glisser |
| **Clignotement** | Les deux alternent |
| **Colorer les différences** | Les pièces ou faces qui diffèrent sont colorées |
| **Différences** | La liste : ajouté, retiré, déplacé, tourné, recoloré. **Précédent** et **Suivant** passent de l'une à l'autre et la cadrent |
| **En-tête** | Les lignes d'en-tête qui diffèrent (description, BFC, catégorie, historique), avec l'ancienne valeur |

Un modèle qui a glissé tout entier est signalé une seule fois, avec la distance, au lieu de lister chaque pièce.

### Comparer avec le brouillon

À part, l'éditeur de modèle garde un **brouillon** de ce que vous n'avez pas enregistré. Après une fermeture imprévue, il peut proposer **Comparer avec le brouillon** : le modèle enregistré à gauche, le brouillon à droite. Rien ne change tant que vous n'avez pas choisi **Garder l'actuel** ou **Prendre le brouillon** ; Échap revient au modèle.
