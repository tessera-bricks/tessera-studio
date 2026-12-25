---
title: "Exporter images et vidéo"
description: "Rendre les caméras de prise de vue en images, en suite d'images ou en vidéo MP4, et exporter le modèle en 3D."
sidebar:
  order: 6
---

:::note
Cette page est écrite d'après le code de l'application. Vérifiez une commande dans l'application si elle compte pour vous.
:::

**Fichier > Exporter > Images et vidéo…** (Viewer, bureau) rend vos caméras de prise de vue et compositions.

## Source et format

| Réglage | Choix |
|---|---|
| **Source** | Une caméra ou composition, ou **Chaque caméra** / **Chaque composition** (un fichier chacune) |
| **Format** | **Image** (PNG), **Vidéo** (MP4) ou **Suite d'images** (un PNG par image) |
| **Images par seconde** | Pour la vidéo et les suites d'images |
| **Durée et images** | **Toute la séquence**, ou la **Zone de travail** de la [timeline](/tessera-studio/fr/viewer/animation/) |
| **Qualité** | **Légère**, **Normale** ou **Haute**, avec la taille approximative en Mo. Les images sont toujours dessinées en pleine qualité, quel que soit le réglage de performance |

Un aperçu de l'image est affiché et se rafraîchit au clic. Sans caméra de prise de vue, la fenêtre demande d'**ajouter d'abord une caméra de prise de vue**.

La taille de l'image est la taille de sortie de la caméra : voir [Caméras de prise de vue](/tessera-studio/fr/viewer/cameras/).

## Informations du fichier

Le titre, l'auteur du modèle et la licence viennent de l'en-tête du modèle. L'**monteur** (votre nom, gardé dans `animation.json`) et le **décorateur** (facultatif, gardé dans `scene.json`) sont crédités aussi. Dans un MP4, les étiquettes sont `author` et `composer`, et une note *Made with Tessera* est ajoutée en commentaire.

## La vidéo demande ffmpeg

Le MP4 demande le programme gratuit `ffmpeg`, trouvé automatiquement ou indiqué dans les [Réglages](/tessera-studio/fr/reference/preferences/). Sans lui, les images et suites d'images fonctionnent toujours. Une fois la vidéo faite, **Ouvrir** la lit et **Afficher dans le dossier** la montre.

## Export 3D : glTF et OBJ

Le modèle lui-même peut être écrit pour d'autres programmes en ligne de commande :

```
tessera-studio export <modèle> <sortie.glb|sortie.obj>
```

L'extension choisit le format : glTF binaire (`.glb`), ou Wavefront OBJ avec son `.mtl` à côté. Les arêtes et les images de texture ne sont pas exportées. Voir [Ligne de commande](/tessera-studio/fr/reference/command-line/).
