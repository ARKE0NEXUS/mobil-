import org.jetbrains.kotlin.gradle.dsl.JvmTarget
import org.jetbrains.kotlin.gradle.tasks.KotlinCompile

plugins {
    id("com.android.application") version "8.13.2" apply false
    id("com.android.library") version "8.13.2" apply false
    id("org.jetbrains.kotlin.android") version "2.3.10" apply false
    id("org.jetbrains.kotlin.plugin.compose") version "2.3.10" apply false
}

subprojects {
    tasks.withType<KotlinCompile>().configureEach {
        compilerOptions {
            jvmTarget.set(JvmTarget.JVM_17)
            allWarningsAsErrors.set(false)
        }
    }
    tasks.withType<Test>().configureEach {
        // Where the tests leave the pictures of the screens; named as a result, so that they
        // come back too when Gradle does not need to run the tests again
        val screens = layout.buildDirectory.dir("screens")
        outputs.dir(screens)
        systemProperty("screens", screens.get().asFile.path)
        systemProperty("robolectric.pixelCopyRenderMode", "hardware")
        systemProperty("robolectric.dependency.repo.url", "https://maven-central.storage-download.googleapis.com/maven2")
        systemProperty("robolectric.dependency.repo.id", "maven-central-mirror")
        maxHeapSize = "2g"
    }
}
