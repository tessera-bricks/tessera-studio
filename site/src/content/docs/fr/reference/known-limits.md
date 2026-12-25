---
title: "Bêta : limites connues"
description: "Ce que la bêta ne fait pas encore, et comment signaler un problème."
sidebar:
  order: 8
---

Tessera Studio est en **bêta**. Il est fait pour être essayé et pour recevoir vos retours : certaines parties sont encore rugueuses, et quelques fonctions manquent. Cette page dit à quoi s'attendre.

## Ouvrir l'application la première fois (macOS)

L'image disque est signée *ad hoc*, sans certificat de développeur Apple : macOS demande donc une confirmation au premier lancement.

1. Glissez **Tessera Studio** dans *Applications* et double-cliquez dessus. macOS dit qu'il ne peut pas vérifier le développeur.
2. Ouvrez **Réglages Système ▸ Confidentialité et sécurité**, descendez jusqu'au message sur Tessera Studio et choisissez **Ouvrir quand même**.
3. Confirmez. Ensuite, il s'ouvre normalement.

Windows peut afficher un avertissement *SmartScreen* (**Informations complémentaires ▸ Exécuter quand même**) et Linux demande que le fichier soit exécutable (`chmod +x`) : aucun de ces deux paquets n'est signé.

## Plateformes

- **macOS (Apple silicon)** est la plateforme sur laquelle la bêta est testée.
- Les paquets **Windows** et **Linux** sont publiés mais ont été peu essayés : attendez-vous à des défauts, et signalez-les.
- Le **Studio web** ne fait pas partie de la bêta.

## Fichiers

- **Les fichiers BrickLink Studio (`.io`) ne s'ouvrent pas encore.** Exportez plutôt un modèle LDraw (`.mpd` ou `.ldr`) depuis cette application.
- Une nouvelle version est **détectée** (un message sur l'écran de démarrage) mais **pas installée pour vous** : téléchargez-la de nouveau.

## Fonctions expérimentales

Elles marchent mais ont servi moins souvent, et certains détails peuvent encore changer :

- les outils de maillage de l'éditeur de pièce (extruder, fusionner, couper un quad suivant sa diagonale, extrusion d'arêtes), les guides, règles et aimants, et l'outil Origine ;
- la comparaison de deux modèles (**Fichier ▸ Comparer**) ;
- les tutoriels « Bac à sable » ;
- le serveur MCP qui laisse un assistant IA piloter le Viewer, l'éditeur de modèle et le mode Notice ;
- les styles de rendu (couleur, argile, BFC, facettes).

## Ce que vous pouvez remarquer

- L'ouverture d'un gros modèle peut figer la fenêtre un instant pendant le chargement.
- Plusieurs éléments de l'interface sont encore en refonte : le panneau Pièces du Viewer, certaines fenêtres de réglages et les réglages de page du mode Notice.
- Les pièces qui se plient (flexibles, câbles, ficelles, ressorts) ne sont pas gérées : LDraw n'a pas de telle pièce.

## Signaler un problème

Utilisez **Aide ▸ Signaler un problème…** (⌥⌘B sur Mac). Cela ouvre un ticket GitHub prérempli et enregistre une archive (version, système, journal) à joindre. Ajoutez le modèle si possible, et une capture de ce que vous avez vu. Après un plantage, le lancement suivant propose de le signaler.

Avant de signaler, les pages [FAQ](/tessera-studio/fr/reference/faq/) et [Récupération](/tessera-studio/fr/reference/recovery/) répondent aux questions courantes.
