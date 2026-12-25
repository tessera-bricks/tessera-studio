---
title: "Réglages et préférences"
description: "La fenêtre Réglages : bibliothèque LDraw, langue, vidéo, données Rebrickable, fichiers récents."
sidebar:
  order: 2.5
---

:::note
Cette page est écrite d'après le code de l'application. Vérifiez une commande dans l'application si elle compte pour vous.
:::

**Édition > Réglages…** (Cmd+, ou Ctrl+,) ouvre la fenêtre des préférences. Elle est dans l'application de bureau ; dans un navigateur, il n'y a pas de telle fenêtre (les quelques choix utiles, comme le sens de rotation de la caméra, sont dans le [chip de vue](/tessera-studio/fr/viewer/view-chip/)).

Les préférences sont gardées dans un seul fichier du dossier de réglages de l'application (voir [Fichiers et dossiers](/tessera-studio/fr/reference/files/)).

## Bibliothèque LDraw

| Commande | Ce qu'elle fait |
|---|---|
| **Dossier** | La bibliothèque utilisée. Il indique *Valide — version …* quand `LDConfig.ldr`, `parts/` et `p/` sont trouvés, *Dossier introuvable ou invalide* sinon. **Changer…** en choisit un autre |
| **Mettre à jour** | Affiché quand une version plus récente existe. Une petite mise à jour ne télécharge que les fichiers modifiés ; quand la version installée est trop ancienne ou inconnue, elle télécharge la bibliothèque complète (environ 147 Mo) |
| **Vérifier les mises à jour au démarrage** | Vérifie une fois au lancement |
| **Réinstaller la version complète** | Télécharge `complete.zip` dans le dossier propre à Tessera et remplace sa copie |

La bibliothèque n'est pas fournie avec Tessera (licence CC BY 2.0, © LDraw.org et ses contributeurs) : voir [La bibliothèque LDraw](/tessera-studio/fr/getting-started/ldraw-library/).

## Langue

**Langue** choisit l'anglais ou le français. L'application démarre dans la langue du système tant que vous n'avez pas choisi.

## Vidéo (ffmpeg)

L'export MP4 demande le programme gratuit `ffmpeg`. Tessera le cherche seul (*Détecté automatiquement*) ; **Choisir…** donne un chemin à la main, **Détecter** cherche à nouveau et **Automatique** oublie votre choix. Sans lui, les images PNG fonctionnent toujours : voir [Exporter images et vidéo](/tessera-studio/fr/viewer/export-video/).

## Données Rebrickable

Trois fichiers CSV gratuits de Rebrickable (environ 4 Mo), téléchargés par Tessera ou pris dans un dossier de votre choix, actualisés une fois par jour au plus. Ils débloquent :

- l'onglet **Officielles** du panneau Couleur (les couleurs réellement produites pour une pièce, et le bouton *Corriger les couleurs officielles*) ;
- l'avertissement orange dans l'arbre du modèle ;
- le contrôle *Couleur non officielle* du [contrôle qualité](/tessera-studio/fr/model-editor/quality-check/).

Désactivées tant qu'elles ne sont pas téléchargées. **Regrouper les couleurs des variantes de moule** permet à une pièce (32123a) de prendre les couleurs de ses variantes de moule (32123b). Les données sont © Rebrickable, utilisées selon leurs conditions, et jamais pour entraîner une IA.

## Fichiers récents

**Fichiers récents** indique combien sont gardés (jusqu'à 200), et **Vider la liste** les efface. La liste elle-même est sur l'écran de démarrage et dans **Fichier > Ouvrir récent**.

## Gardé ailleurs

Le sens de rotation de la caméra, la couleur de l'argile, le niveau de qualité, le port et les dossiers du [MCP](/tessera-studio/fr/reference/mcp/) et l'avancement des tutoriels sont gardés dans le même fichier, mais se changent là où on s'en sert.
