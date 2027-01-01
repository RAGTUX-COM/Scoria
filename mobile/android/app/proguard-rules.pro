-keepclasseswithmembers class cc.scoria.mobile.ScoriaNative {
    native <methods>;
}

-keepattributes *Annotation*, InnerClasses
-dontnote kotlinx.serialization.AnnotationsKt
-keepclassmembers class cc.scoria.mobile.** {
    *** Companion;
}
-keepclasseswithmembers class cc.scoria.mobile.** {
    kotlinx.serialization.KSerializer serializer(...);
}
