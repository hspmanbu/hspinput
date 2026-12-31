# 保留所有 JNI 原生方法签名，避免 R8 混淆后 Rust 侧找不到符号
-keepclasseswithmembernames,includedescriptorclasses class * {
    native <methods>;
}

-keep class app.qingjian.inputmethod.core.Native { *; }

# SherpaRecognizer 通过反射调用 sherpa-onnx Kotlin/Java 类与 setter/getter
-keep class com.k2fsa.sherpa.onnx.** { *; }
-dontwarn com.k2fsa.sherpa.onnx.**

# 键盘面板通过 Class.forName(actionId) 动态跳转设置页面
-keep class app.qingjian.inputmethod.settings.page.** { *; }

# 保留注解与泛型签名供反射使用
-keepattributes *Annotation*,Signature,InnerClasses,EnclosingMethod
