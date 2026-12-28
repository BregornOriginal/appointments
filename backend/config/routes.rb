# frozen_string_literal: true

Rails.application.routes.draw do
  namespace :api do
    namespace :v1 do
      get 'health', to: 'health#show'
      get 'legal_documents/current', to: 'legal_documents#current'

      namespace :public do
        resources :clinics, only: %i[index show], param: :slug do
          get :availability, to: 'availability#index'
        end
      end

      namespace :auth do
        get 'csrf', to: 'csrf#show'
        post 'registrations', to: 'registrations#create'
        post 'confirmations', to: 'confirmations#create'
        post 'confirmations/resend', to: 'confirmations#resend'

        post 'sessions', to: 'sessions#create'
        get 'session', to: 'sessions#show'
        delete 'session', to: 'sessions#destroy'
        get 'sessions', to: 'sessions#index'
        delete 'sessions/:public_id', to: 'sessions#revoke'
        delete 'sessions', to: 'sessions#revoke_all'

        post 'password_resets', to: 'password_resets#create'
        put 'password_resets', to: 'password_resets#update'
      end

      namespace :me do
        resource :profile, only: %i[show update]
        resource :password, only: %i[update]
        resources :legal_acceptances, only: %i[index create]
        post 'deactivate', to: 'deactivations#create'
      end

      resources :organizations, only: %i[index show create update], param: :public_id do
        member do
          post :submit_review
        end

        resources :memberships, controller: 'organization_memberships', only: %i[index], param: :public_id do
          member do
            post :revoke
          end
        end

        resources :invitations, controller: 'organization_invitations', only: %i[index create], param: :public_id do
          member do
            post :revoke
          end
        end

        resource :clinic, only: %i[show create update] do
          post :publish
          post :unpublish
          resource :calendar, controller: 'clinic_calendars', only: %i[show]

          resources :professionals, only: %i[index create update], param: :public_id do
            member do
              put :services, action: :update_services
            end

            resources :schedules, controller: 'professional_schedules', only: %i[index create update destroy], param: :public_id
            resources :time_offs, controller: 'professional_time_offs', only: %i[index create destroy], param: :public_id
          end

          resources :services, only: %i[index create update], param: :public_id
        end
      end

      get 'invitations/:token', to: 'organization_invitations#preview'
      post 'invitations/accept', to: 'organization_invitations#accept'

      namespace :admin do
        resources :organizations, only: %i[index], param: :public_id do
          member do
            post :approve
            post :reject
            post :suspend
            post :reinstate
            post :close
          end
        end

        resources :users, only: %i[index], param: :public_id do
          member do
            post :suspend
            post :reactivate
          end
        end

        resources :audit_events, only: %i[index]
      end
    end
  end
end
