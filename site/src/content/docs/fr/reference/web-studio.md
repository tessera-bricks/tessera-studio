---
title: "Studio dans le navigateur"
description: "Ouvrir Tessera dans une page web : paramètres d'adresse, navigateurs, différences avec l'application de bureau."
sidebar:
  order: 5
---

Le studio complet existe aussi sous forme de page web (`studio.html`), avec les trois modes (Viewer, Éditer, Notice) et l'éditeur de pièce. Il demande un navigateur récent avec WebGPU (Chrome) ; Safari utilise WebGL2, et `backend=gl` l'essaie ailleurs.

Le viewer seul, sans interface, est l'élément `<tessera-viewer>` décrit dans la section [viewer Tessera Engine](/tessera-engine/).

La démo en ligne est désactivée pour le moment, le temps de trouver un hébergement pour la bibliothèque LDraw. Pour essayer le studio web, compilez-le vous-même : `make web && make serve-web`.

## Paramètres d'adresse

| Paramètre | Effet |
|---|---|
| `model=/chemin/modele.mpd` | Le modèle à ouvrir (par défaut : un modèle vide à éditer ; « Ouvrir… » choisit un fichier local) |
| `part=/chemin/piece.dat` | L'éditeur de pièce sur cette pièce (`?part=` seul : une nouvelle pièce) ; une pièce n'a que cet éditeur |
| `mode=viewer\|edit\|notice` | Le mode de départ (par défaut `viewer`, ou `edit` sans modèle) |
| `scene=/chemin/x.scene.json` | Une scène enregistrée par le studio |
| `stage=showroom` | Démarrer dans un décor |
| `ldraw=/ldraw` | L'adresse d'où la bibliothèque est servie |
| `index=./ldraw-parts.txt` | La liste derrière la zone de recherche (`./ldraw-index.txt` pour une pièce) |
| `embed=1` | Hide the page header (the page is shown inside another one, as in the documentation demo) |
| `embed=1` | Masque l'en-tête de la page (la page est affichée dans une autre, comme dans la démo de la documentation) |
| `lang=fr\|en` | La langue de l'interface (par défaut : le dernier choix du sélecteur EN / FR en haut de la page, sinon `en`) |
| `backend=gl\|webgpu` | WebGL2 ou WebGPU (par défaut WebGPU, sauf sous WebKit — Safari, iPhone — qui reçoit WebGL2) |

Exemple : `studio.html?model=/models/m.mpd&mode=notice`.

## Différences avec l'application de bureau

- Pas de système de fichiers : on ouvre un fichier local par le dialogue du navigateur.
- Pas de serveur MCP, pas de dialogues de dossiers.
- Les réglages de la notice ne sont pas enregistrés.
