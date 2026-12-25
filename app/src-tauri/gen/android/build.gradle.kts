buildscript {
    repositories {
        google()
        mavenCentral()
    }
    dependencies {
        classpath("com.android.tools.build:gradle:9.5.2")
        classpath("org.jetbrains.kotlin:kotlin-gradle-plugin:2.2.10")
    }
}

allprojects {
    repositories {
        google()
        mavenCentral()
    }
}

// Le code Android de Tauri est lu dans le cache de cargo, commun à tous les projets : ne rien y écrire.
subprojects {
    if (name != "app") layout.buildDirectory.set(rootProject.layout.projectDirectory.dir("build/$name"))
}

tasks.register("clean").configure {
    delete("build")
}

