# Publier une version

## Une seule fois : la clé de publication

Elle prouve qu'une version vient bien de toi. Les applis installées refusent toute mise à jour qui n'est pas signée avec elle.

1. Branche une clé USB (ici `E:`), et lance dans le dossier du projet :

```powershell
cargo run --release -p declined-crypto --example release_tool -- keygen E:\
```

2. Copie **seulement** la clé publique dans le projet :

```powershell
Copy-Item E:\release-key.pub crates\declined-crypto\release-key.pub
```

3. Copie `release-key.secret` sur une deuxième clé USB, range les deux, et débranche-les.

- **Perdue** : plus aucune mise à jour possible pour les applis déjà installées. Tout le monde devra réinstaller à la main.
- **Volée** : quelqu'un peut publier une fausse mise à jour que les applis accepteront. Ne la mets ni dans le dépôt, ni dans un cloud, ni dans une conversation.

## À chaque version

1. Augmente `version` dans `Cargo.toml`, `app/src-tauri/tauri.conf.json` et `app/ui/package.json` (le même numéro partout, toujours plus grand que le précédent).
2. Écris les nouveautés dans un fichier texte, une par ligne, en commençant par `- `.
3. Branche la clé USB et lance :

```powershell
powershell -NoProfile -File outils/publier.ps1 -Cle E:\release-key.secret -Depot compte/declined -Notes nouveautes.txt
```

Le script construit l'installeur, le signe, **rouvre l'installeur fini pour vérifier la signature de ce qui sera vraiment installé**, puis affiche la commande `gh release create` à lancer. Il n'envoie rien tout seul.

Sans `-Cle`, il construit un installeur non signé, pour essayer.
