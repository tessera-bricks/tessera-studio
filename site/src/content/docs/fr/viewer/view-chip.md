---
title: "Le chip de vue : angles, montage, vignette, stéréo"
description: "Le chip en haut à gauche de la vue 3D : vue libre, angles, caméras de prise de vue, Montage, vignette du fichier, 3D stéréo, et les aides de placement de l'éditeur de modèle."
sidebar:
  order: 1.5
---

:::note
Cette page est écrite d'après le code de l'application. Vérifiez une commande dans l'application si elle compte pour vous.
:::

Le **chip** en haut à gauche de la vue 3D dit à travers quoi vous regardez : *Vue libre*, un angle, une caméra de prise de vue, *Montage*. Cliquez-le pour ouvrir un menu ; le **cadenas** à côté fige la vue.

## Vue libre, angles et recentrage

En haut du menu, trois boutons : **Libre** (retour à la caméra propre à l'application, quelle que soit la caméra à travers laquelle vous regardiez), **Montage** (voir plus bas, Viewer seulement) et **Recentrer** (<kbd>F</kbd>), qui cadre le modèle entier.

En dessous, **Angles** : *3/4 (par défaut)*, *Face*, *Arrière*, *Droite*, *Gauche*, *Dessus* et *Dessous*. Le chip affiche l'angle tant que vous ne bougez pas la vue.

## Caméras de prise de vue

La liste **Caméras de prise de vue** (le Viewer) a une ligne par caméra, avec <kbd>Alt</kbd>+<kbd>1</kbd> à <kbd>9</kbd> pour les neuf premières. Cliquer une ligne regarde à travers cette caméra ; cliquer celle où vous êtes revient à la vue libre. L'engrenage ouvre les réglages de cette caméra dans le [panneau Caméras](/tessera-studio/fr/viewer/cameras/), **Gérer…** ouvre le panneau, et **Depuis cette vue** crée une caméra de ce qui est à l'écran. Une composition, s'il y en a une, est listée de la même façon.

Regarder à travers une caméra ajuste la vue 3D au cadre de sortie de la caméra (16:9, par exemple) : ce que vous voyez est ce que contiendra l'image.

## Le cadenas

Fermé, la souris ne peut plus bouger la vue (ni la caméra à travers laquelle vous regardez). Une tentative fait clignoter la bordure de la zone 3D et le cadenas. <kbd>L</kbd> le bascule.

## Montage (montage final)

**Montage** montre l'animation comme au montage final : les **coupes** de la [timeline](/tessera-studio/fr/viewer/animation/) choisissent la caméra, où que soit la tête de lecture, et la vue a toujours le cadre de sortie. La souris ne la recadre pas. Le chip affiche *Montage · nom de la caméra*.

Lire l'animation suit déjà les coupes. Le Montage fait que la vue en pause ressemble à celle de la lecture : c'est pourquoi le Studio web s'ouvre en Montage quand le modèle a des coupes.

## Vignette du fichier

Sous **Vignette du fichier**, **Cadrer…** permet de choisir l'image qui représente l'archive dans l'aperçu d'un gestionnaire de fichiers. Le chip passe à *Vignette* et la vue montre un cadre 16:9 (640 × 360) : placez le modèle dedans, puis **Définir la vignette** (ou **Annuler**). **Revenir à l'écran** oublie le choix, l'application dessine alors la vignette elle-même.

L'image et la pose sont gardées dans l'archive `.tsra` (`thumbnail.png`, `thumbnail.json`) : enregistrez le document pour les conserver. Cette commande n'est pas dans l'éditeur de modèle.

## Stéréo (3D)

**Stéréo (3D)** dessine deux yeux :

| Mode | Pour |
|---|---|
| **Non** | Vue normale |
| **Côte à côte** | Un écran 3D ou un casque, œil gauche à gauche |
| **Croisée** | Vision croisée : œil droit à gauche |
| **Anaglyphe** (rouge/cyan) | Lunettes rouge et cyan |

**Écart des yeux** (un pourcentage de la distance au modèle, de 0,5 % à 12 %) règle la force du relief. Trop fatigue : commencez bas.

## Inverser la rotation

Par défaut, <kbd>Option</kbd> + glisser (ou le bouton du milieu) tourne la caméra dans un sens ; **Inverser la rotation caméra** l'inverse. Sur le bureau, c'est dans les **Réglages** de l'application ; dans un navigateur, qui n'a pas de fenêtre de réglages, c'est en bas de ce menu.

## Aides de placement (éditeur de modèle)

Dans l'éditeur de modèle, le panneau d'affichage a un bloc du sol :

| Commande | Effet |
|---|---|
| **Grille de placement** | Dessine la grille sous le modèle |
| **Boîte d'encombrement** | Dessine la boîte autour du modèle, avec sa largeur, sa longueur et sa hauteur |
| **Unité des cotes** | **Tenons** (20 LDU), **mm** (0,4 mm par LDU) ou **LDU** |
