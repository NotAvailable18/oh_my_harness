package com.moh.companion

import android.app.Activity
import android.app.Application
import android.os.Bundle
import com.moh.companion.notify.NotifyChannels

class MohApp : Application() {
    lateinit var container: AppContainer
        private set

    override fun onCreate() {
        super.onCreate()
        container = AppContainer(this)
        NotifyChannels.createAll(this)
        // Видимость приложения нужна для правила «не уведомлять, пока приложение открыто»
        registerActivityLifecycleCallbacks(object : ActivityLifecycleCallbacks {
            override fun onActivityStarted(activity: Activity) = container.onActivityVisibilityChanged(1)
            override fun onActivityStopped(activity: Activity) = container.onActivityVisibilityChanged(-1)
            override fun onActivityCreated(activity: Activity, savedInstanceState: Bundle?) = Unit
            override fun onActivityResumed(activity: Activity) = Unit
            override fun onActivityPaused(activity: Activity) = Unit
            override fun onActivitySaveInstanceState(activity: Activity, outState: Bundle) = Unit
            override fun onActivityDestroyed(activity: Activity) = Unit
        })
    }
}
