---
title: "Pages et étapes"
description: "Mettre en page une notice de montage : pages, étapes, chapitres."
sidebar:
  order: 1
---

Le mode **Notice** transforme un modèle en notice de montage : des pages d'étapes, avec les pièces nécessaires à chaque étape. Il indique le nombre de pages et d'étapes (*N pages · M étapes*) et montre une bande de pages.

## Pages et étapes

Le panneau **Pages et étapes** règle le nombre d'étapes par page et la mise en page (une grille). Un chapitre regroupe les étapes d'un sous-modèle ; chaque chapitre peut finir par une page qui montre où le sous-modèle se pose sur son parent.

Les réglages s'appliquent à **Cette étape**, à un **Chapitre**, ou à tout le document :

- **Rendu de l'étape** : *Contour jaune sur les pièces nouvelles*, *Estomper l'existant* (de combien les pièces précédentes sont estompées), *Cadrer chaque étape sur la page* ;
- **Vue 3D** d'une étape : *Copier la vue de l'étape précédente* garde la caméra, sinon chaque étape est cadrée seule ;
- les arêtes, les lignes conditionnelles et le style du modèle (couleur, argile ou fantôme).

Une page peut être coupée en deux (automatique, haut et bas, ou côte à côte) quand une étape ne tient pas.

## Se déplacer

**←** et **→**, ou **Page haut** et **Page bas**, changent d'étape ; **Ctrl + molette** ou un pincement zoome la page ; **Ajuster** la cale sur la fenêtre ; le plein écran se quitte avec **Échap**.

## Enregistrer

Les réglages de la notice sont enregistrés dans `<modèle>.notice.json`, à côté du modèle, ou dans l'archive `.tsra` (voir [fichiers](/tessera-studio/fr/reference/files/)). Dans le navigateur, ils ne sont pas enregistrés.
