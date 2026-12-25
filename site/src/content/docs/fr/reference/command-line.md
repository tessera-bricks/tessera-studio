---
title: "Ligne de commande"
description: "Les commandes de l'application de bureau : ouvrir une fenêtre, produire des images, des notices, des exports, des contrôles."
sidebar:
  order: 3
---

L'application de bureau se pilote aussi depuis un terminal. `tessera-studio --help` liste tout ; lancé sans commande, le studio s'ouvre sur un éditeur de modèle vide.

Pour une version compilée depuis les sources :

```sh
cargo run --release -p tessera-studio -- <commande> …
```

## Ouvrir une fenêtre

| Commande | Effet |
|---|---|
| `studio [modèle \| pièce.dat]` | La fenêtre unifiée. `--mode viewer\|edit\|notice` (défaut `viewer`), `--stage PRÉRÉGLAGE\|FICHIER`, `--scene FICHIER`, `--split` |
| `view <modèle>` | Comme `studio --mode viewer` |
| `edit [modèle]` | L'éditeur de modèle |
| `part [pièce.dat]` | L'éditeur de pièce |
| `gallery <modèle\|dossier>… [--cols N]` | Une grille de modèles |
| `setup` | La fenêtre de la bibliothèque LDraw |

Une archive `.tsra` ouvre son modèle et lui applique son décor, ses caméras et son animation.

## Sans fenêtre

| Commande | Effet |
|---|---|
| `shot <modèle> <sortie.png> [--size LxH] [--yaw DEG] [--pitch DEG] [--step N]` | Produit une image |
| `notice <modèle> <sortie.pdf\|dossier> [--per-page N] [--size LxH] [--landscape] [--fade F] [--notice FICHIER]` | Produit la notice de montage |
| `archive <modèle> <sortie.tsra> [--scene FICHIER] [--parts a,b,c] [--name TEXTE] [--thumbnail FICHIER.png]` | Crée une archive |
| `export <modèle> <sortie.glb\|sortie.obj>` | Export 3D |
| `bom <modèle> [sortie.csv]` | Liste des pièces |
| `check <modèle> [sortie] [--format json\|csv\|text] [--rebrickable DOSSIER] [--fail-on error\|warning\|never]` | Contrôle de qualité ; code de sortie 1 si un problème de ce niveau est trouvé |
| `thumbnail <modèle\|dossier>… [--force]` | Les images d'aperçu du Finder |

## Options communes

| Option | Effet |
|---|---|
| `--ldraw DOSSIER` | La bibliothèque LDraw à utiliser |
| `--lang fr\|en` | La langue (sinon `TESSERA_LANG`, sinon celle du système) |
| `--perf` | Affiche les mesures de performance (F3 les montre ou les cache) |
| `--mcp`, `--mcp-http` | Pilotage par un assistant : voir [Pilotage par MCP](/tessera-studio/fr/reference/mcp/) |

## Dépannage

`tessera-tools` est un second programme qui fonctionne même si le studio ne démarre pas :

```sh
cargo run --release -p tessera-studio --bin tessera-tools -- doctor
```

Ses commandes : `setup`, `doctor [--deep] [--offline]`, `bench <modèle>`, `ldraw status | install | update`.
