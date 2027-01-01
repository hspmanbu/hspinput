plugins {
    alias(libs.plugins.android.application)
    alias(libs.plugins.kotlin.android)
}

// 仓库根（ime/）：Rust workspace 与随包数据都从这里取。
val repoRoot = rootDir.resolve("../..").canonicalFile
val nativeLibs = layout.buildDirectory.dir("native/jniLibs")
val bundledAssets = layout.buildDirectory.dir("bundled/assets")
val androidAbis = providers.gradleProperty("androidAbis").orElse("arm64-v8a").get()
    .split(",").map(String::trim).filter(String::isNotEmpty)
require(androidAbis.isNotEmpty() && androidAbis.all { it in setOf("arm64-v8a", "x86_64") }) {
    "androidAbis must contain arm64-v8a or x86_64"
}

// 版本号取 core/Cargo.toml；versionCode = 主*10000 + 次*100 + 修订，-dev、-beta.N 与正式版同号（同号可以互相覆盖安装）
val appVersion = rootDir.resolve("core/Cargo.toml").readLines()
    .first { it.startsWith("version = ") }
    .substringAfter('"').substringBefore('"')
val appVersionCode = appVersion.substringBefore('-').split('.').map(String::toInt)
    .let { (major, minor, patch) -> major * 10000 + minor * 100 + patch }

// 开发版与测试版的版本名接 git 短哈希（0.4.2-dev-1a2b3c4、0.4.2-beta.1-1a2b3c4，工作区有改动加 +），与桌面安装包、「关于」页一致，
// 看得出装的是哪个提交；拿不到 git 时只写版本号，正式版不接
fun git(vararg args: String): String = providers.exec {
    commandLine("git", "-C", repoRoot.path, *args)
    isIgnoreExitValue = true
}.standardOutput.asText.get().trim()
val appVersionName = if ('-' in appVersion) {
    val rev = git("rev-parse", "--short=7", "HEAD")
    when {
        rev.isEmpty() -> appVersion
        git("status", "--porcelain").isNotEmpty() -> "$appVersion-$rev+"
        else -> "$appVersion-$rev"
    }
} else {
    appVersion
}

// 发版 CI 可通过 Secrets 覆盖签名；未配 Secrets 时使用仓库内固定自用签名（保证每次 release 包签名一致，支持直接覆盖升级）
val releaseKeystore = System.getenv("QINGJIAN_ANDROID_KEYSTORE")?.takeIf { it.isNotEmpty() }
val selfKeystore = rootDir.resolve("self-release.jks")

android {
    namespace = "app.qingjian.inputmethod"
    compileSdk = 36
    ndkVersion = "29.0.13599879"

    defaultConfig {
        applicationId = "app.hspinput.inputmethod"
        minSdk = 26
        targetSdk = 36
        versionCode = appVersionCode
        versionName = appVersionName
        ndk { abiFilters += androidAbis }
    }

    signingConfigs {
        create("release") {
            if (releaseKeystore != null) {
                storeFile = file(releaseKeystore)
                storePassword = System.getenv("QINGJIAN_ANDROID_KEYSTORE_PASSWORD")
                keyAlias = System.getenv("QINGJIAN_ANDROID_KEY_ALIAS")
                keyPassword = System.getenv("QINGJIAN_ANDROID_KEY_PASSWORD")
            } else if (selfKeystore.isFile) {
                storeFile = selfKeystore
                storePassword = "hspinput-self-release"
                keyAlias = "hspinput"
                keyPassword = "hspinput-self-release"
            }
        }
    }

    packaging {
        jniLibs {
            // 压缩存储 .so（sherpa-onnx + Rust 核心库），显著降低 APK 体积
            useLegacyPackaging = true
        }
    }

    buildFeatures {
        buildConfig = true
    }

    testOptions {
        // 拖删步数这类纯函数用 JVM 单测覆盖，不调 Android API；让 android.jar 的桩返回默认值即可
        unitTests.isReturnDefaultValues = true
    }

    buildTypes {
        debug {
            // 手机上装着发版签名的包时并排装调试版（-PsideBySide），不用卸载、不丢数据；改叫「青简测试」，桌面与输入法列表里分得清
            if (project.hasProperty("sideBySide")) {
                applicationIdSuffix = ".dev"
                versionNameSuffix = "-test"
            }
        }
        release {
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(
                getDefaultProguardFile("proguard-android-optimize.txt"),
                "proguard-rules.pro",
            )
            if (releaseKeystore != null || selfKeystore.isFile) {
                signingConfig = signingConfigs.getByName("release")
            }
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    sourceSets["main"].apply {
        jniLibs.srcDir(nativeLibs)
        assets.srcDir(bundledAssets)
    }
    if (project.hasProperty("sideBySide")) sourceSets["debug"].res.srcDir("src/sideBySide/res")
}

kotlin {
    compilerOptions {
        jvmTarget = org.jetbrains.kotlin.gradle.dsl.JvmTarget.JVM_17
    }
}

// Rust 侧：cargo ndk 编出 libqingjian_android.so，放进 jniLibs 源目录。要先 `cargo install cargo-ndk`。
val cargoNdk by tasks.registering(Exec::class) {
    group = "qingjian"
    description = "cargo ndk 编译 qingjian-android（${androidAbis.joinToString()}，release）"
    workingDir = repoRoot
    val ndkDir = android.sdkDirectory.resolve("ndk/${android.ndkVersion}")
    environment("ANDROID_NDK_HOME", ndkDir.absolutePath)
    commandLine(
        "cargo", "ndk",
        *androidAbis.flatMap { listOf("-t", it) }.toTypedArray(),
        "--platform", "26",
        "-o", nativeLibs.get().asFile.absolutePath,
        "build", "-p", "qingjian-android", "--release",
    )
    // 增量交给 cargo 判断，这里每次都跑
    outputs.upToDateWhen { false }
}

// 随包数据：data/generated/ 的产品数据优先，没有就退回 assets/sample/ 样例（与 mac 的 bundle.sh 同一规矩）。
val stageData by tasks.registering(Sync::class) {
    group = "qingjian"
    description = "把随包数据放进 assets/data/"
    val generated = repoRoot.resolve("data/generated")
    val hasGenerated = generated.resolve("dict.qj").isFile
    into(bundledAssets.map { it.dir("data") })
    if (hasGenerated) {
        // 随包词库按 tools/release/dicts.lock 从词库仓库取，语言模型升级为完整版 zhangju-full.qjm（mmap 只读零额外内存），并随包携带精选现代常用词库 dicts/modern.qj；精简越南语与五笔码表。
        // 其他释义表与领域词库在设置里下载
        from(generated) { include("dict.qj", "zhangju-full.qjm", "zhangju-lite.qjm", "glossary-en.qj", "glossary-zh.qj", "english.qj", "dicts/idioms.qj", "dicts/modern.qj", "dicts/general.qj", "reigns.tsv", "misreadings.tsv", "chars/*.tsv") }
    } else {
        from(repoRoot.resolve("assets/sample")) { include("dict.tsv", "glossary-en.tsv", "english.tsv", "chars/*.tsv") }
    }
    from(repoRoot.resolve("assets/emoji")) { include("emoji-zh.tsv", "emoji-en.tsv") }
    // 词汇等级表（英语 CEFR、日语 JLPT），生词本按级筛与统计页按级分用
    from(repoRoot.resolve("assets/levels")) { include("levels-*.tsv") }
}

tasks.named("preBuild") {
    dependsOn(cargoNdk, stageData)
}

dependencies {
    implementation(fileTree(mapOf("dir" to "libs", "include" to listOf("*.aar"))))
    implementation("androidx.autofill:autofill:1.3.0")
    testImplementation("junit:junit:4.13.2")
}
